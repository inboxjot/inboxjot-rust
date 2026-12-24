use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use inboxjot::{
  BatchEmail, CreateVersion, EraseContact, ErasureStatus, Error, ErrorName, Inboxjot,
  SegmentCondition, SegmentMembers, SendCampaign, SendEmail, SendTestCampaign,
  UpdateContact, UpdateEmail, UpdateVersion, UploadImage,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct Reply {
  status: u16,
  headers: &'static str,
  body: String,
}

#[derive(Clone, Debug)]
struct Recorded {
  method: String,
  path: String,
  headers: Vec<(String, String)>,
  body: String,
  bytes: Vec<u8>,
}

impl Recorded {
  fn header(&self, name: &str) -> Option<&str> {
    self
      .headers
      .iter()
      .find(|(key, _)| key == name)
      .map(|(_, value)| value.as_str())
  }

  fn json(&self) -> Value {
    serde_json::from_str(&self.body).unwrap()
  }
}

struct Mock {
  url: String,
  requests: Arc<Mutex<Vec<Recorded>>>,
}

impl Mock {
  fn client(&self) -> Inboxjot {
    Inboxjot::builder("ibx_test").base_url(&self.url).build()
  }

  fn requests(&self) -> Vec<Recorded> {
    self.requests.lock().unwrap().clone()
  }
}

fn reply(status: u16, body: impl ToString) -> Option<Reply> {
  reply_with(status, "", body)
}

fn reply_with(status: u16, headers: &'static str, body: impl ToString) -> Option<Reply> {
  let body = body.to_string();
  Some(Reply { status, headers, body })
}

async fn start_mock(replies: Vec<Option<Reply>>) -> Mock {
  start_mock_with(|_| replies).await
}

async fn start_mock_with(build: impl FnOnce(&str) -> Vec<Option<Reply>>) -> Mock {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let url = format!("http://{}", listener.local_addr().unwrap());
  let replies = build(&url);

  let requests = Arc::new(Mutex::new(Vec::new()));
  let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
  let recorded = requests.clone();

  tokio::spawn(async move {
    loop {
      let (stream, _) = listener.accept().await.unwrap();
      let recorded = recorded.clone();
      let queue = queue.clone();

      tokio::spawn(async move {
        let (request, stream) = read_request(stream).await;
        recorded.lock().unwrap().push(request);

        let next = queue.lock().unwrap().pop_front().flatten();
        if let Some(reply) = next {
          write_reply(stream, reply).await;
        }
      });
    }
  });

  Mock { url, requests }
}

async fn read_request(mut stream: TcpStream) -> (Recorded, TcpStream) {
  let mut buffer = Vec::new();
  let mut chunk = [0_u8; 4096];

  let head_end = loop {
    let bytes_read = stream.read(&mut chunk).await.unwrap();
    buffer.extend_from_slice(&chunk[..bytes_read]);

    let separator = buffer.windows(4).position(|window| window == b"\r\n\r\n");
    if let Some(position) = separator {
      break position + 4;
    }
  };

  let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
  let mut lines = head.lines();
  let mut request_line = lines.next().unwrap().split(' ');
  let method = request_line.next().unwrap().to_owned();
  let path = request_line.next().unwrap().to_owned();

  let headers: Vec<(String, String)> = lines
    .filter_map(|line| line.split_once(':'))
    .map(|(key, value)| (key.to_lowercase(), value.trim().to_owned()))
    .collect();
  let content_length = headers
    .iter()
    .find(|(key, _)| key == "content-length")
    .map_or(0, |(_, value)| value.parse().unwrap());

  let body_end = head_end + content_length;
  while buffer.len() < body_end {
    let bytes_read = stream.read(&mut chunk).await.unwrap();
    buffer.extend_from_slice(&chunk[..bytes_read]);
  }

  let bytes = buffer[head_end..body_end].to_vec();
  let body = String::from_utf8_lossy(&bytes).into_owned();
  (Recorded { method, path, headers, body, bytes }, stream)
}

async fn write_reply(mut stream: TcpStream, reply: Reply) {
  let status_line = format!("HTTP/1.1 {} X\r\n", reply.status);
  let fixed_headers = format!(
    "content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n",
    reply.body.len()
  );
  let response =
    format!("{status_line}{fixed_headers}{}\r\n{}", reply.headers, reply.body);

  stream.write_all(response.as_bytes()).await.unwrap();
  stream.shutdown().await.unwrap();
}

fn welcome_email() -> SendEmail {
  SendEmail {
    from: Some("Acme <hi@acme.dev>".into()),
    to: vec!["ada@example.com".into()],
    subject: Some("Welcome".into()),
    html: Some("<p>Hi</p>".into()),
    ..SendEmail::default()
  }
}

fn rate_limited() -> Value {
  json!({
      "name": "rate_limit_exceeded",
      "status": 429,
      "message": "Too many requests",
      "errors": [],
      "request_id": "req_1"
  })
}

fn concurrent() -> Value {
  json!({
      "name": "concurrent_idempotent_requests",
      "status": 409,
      "message": "A request with this key is still running",
      "errors": [],
      "request_id": null
  })
}

fn server_error() -> Value {
  json!({
      "name": "unknown_error",
      "status": 500,
      "message": "Something went wrong. Please try again later.",
      "errors": [],
      "request_id": "req_2"
  })
}

#[tokio::test]
async fn sends_an_email_with_auth_and_idempotency_headers() {
  let mock = start_mock(vec![reply(202, json!({ "id": "eml_1" }))]).await;

  let queued = mock
    .client()
    .emails()
    .idempotency_key("welcome-ada")
    .send(&welcome_email())
    .await
    .unwrap();
  assert_eq!(queued.id, "eml_1");

  let requests = mock.requests();
  let request = &requests[0];
  assert_eq!(request.method, "POST");
  assert_eq!(request.path, "/v1/emails");

  assert_eq!(request.header("authorization"), Some("Bearer ibx_test"));
  assert_eq!(request.header("idempotency-key"), Some("welcome-ada"));
  assert_eq!(request.header("content-type"), Some("application/json"));
  assert!(request.header("user-agent").unwrap().starts_with("inboxjot-rust/"));

  assert_eq!(
    request.json(),
    json!({
        "from": "Acme <hi@acme.dev>",
        "to": ["ada@example.com"],
        "subject": "Welcome",
        "html": "<p>Hi</p>"
    })
  );
}

#[tokio::test]
async fn omits_the_idempotency_header_without_a_key() {
  let canceled_reply = reply(200, json!({ "id": "eml_1", "status": "canceled" }));
  let mock = start_mock(vec![canceled_reply]).await;

  let canceled = mock.client().emails().cancel("eml_1").await.unwrap();
  assert_eq!(canceled.status, inboxjot::EmailStatus::Canceled);

  let request = &mock.requests()[0];
  assert_eq!(request.path, "/v1/emails/eml_1/cancel");
  assert_eq!(request.header("idempotency-key"), None);
  assert_eq!(request.body, "");
}

#[tokio::test]
async fn retries_a_concurrent_idempotent_request_with_the_same_key() {
  let mock = start_mock(vec![
    reply_with(409, "retry-after: 0\r\n", concurrent()),
    reply(202, json!({ "data": [{ "id": "eml_1" }, { "id": "eml_2" }] })),
  ])
  .await;

  let email = BatchEmail {
    from: Some("Acme <hi@acme.dev>".into()),
    to: vec!["ada@example.com".into()],
    subject: Some("Welcome".into()),
    html: Some("<p>Hi</p>".into()),
    ..BatchEmail::default()
  };
  let emails = [email.clone(), email];

  let batch = mock
    .client()
    .emails()
    .idempotency_key("k1")
    .batch(&emails)
    .await
    .unwrap();
  assert_eq!(batch.data.len(), 2);

  let requests = mock.requests();
  assert_eq!(requests.len(), 2);
  assert_eq!(requests[1].header("idempotency-key"), Some("k1"));
  assert_eq!(requests[0].body, requests[1].body);
}

#[tokio::test]
async fn retries_a_rate_limited_post() {
  let mock = start_mock(vec![
    reply_with(429, "retry-after: 0\r\n", rate_limited()),
    reply(202, json!({ "contact_id": "con_1" })),
  ])
  .await;

  let event = inboxjot::Event {
    event: "signed_up".into(),
    email: Some("ada@example.com".into()),
    ..inboxjot::Event::default()
  };

  let tracked = mock.client().events().send(&event).await.unwrap();
  assert_eq!(tracked.contact_id, "con_1");
  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn sends_a_batch_of_events() {
  let body = json!({ "data": [{ "contact_id": "con_1" }, { "contact_id": "con_1" }] });
  let mock = start_mock(vec![reply(202, body)]).await;

  let events = [
    inboxjot::Event {
      id: Some("evt_1".into()),
      event: "signed_up".into(),
      email: Some("ada@example.com".into()),
      user_id: Some("usr_1".into()),
      ..inboxjot::Event::default()
    },
    inboxjot::Event {
      event: "paid".into(),
      user_id: Some("usr_1".into()),
      occurred_at: Some("2026-11-14T09:30:00Z".into()),
      ..inboxjot::Event::default()
    },
  ];

  let tracked = mock.client().events().batch(&events).await.unwrap();
  assert_eq!(tracked.data.len(), 2);

  let request = &mock.requests()[0];
  assert_eq!(request.path, "/v1/events/batch");
  assert_eq!(
    request.body,
    r#"[{"id":"evt_1","event":"signed_up","email":"ada@example.com","user_id":"usr_1"},{"event":"paid","user_id":"usr_1","occurred_at":"2026-11-14T09:30:00Z"}]"#
  );
}

#[tokio::test]
async fn stops_after_max_retries() {
  let mock = start_mock(vec![
    reply_with(429, "retry-after: 0\r\n", rate_limited()),
    reply_with(429, "retry-after: 0\r\n", rate_limited()),
  ])
  .await;

  let client = Inboxjot::builder("ibx_test")
    .base_url(&mock.url)
    .max_retries(1)
    .build();

  let error = client.emails().send(&welcome_email()).await.unwrap_err();
  assert_eq!(error.name(), Some(ErrorName::RateLimitExceeded));
  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn does_not_retry_a_server_error_on_a_post_without_a_key() {
  let mock = start_mock(vec![reply(500, server_error())]).await;

  let error = mock.client().emails().send(&welcome_email()).await.unwrap_err();
  let Error::Api(error) = error else {
    panic!("expected an API error");
  };

  assert_eq!(error.name, ErrorName::UnknownError);
  assert_eq!(error.request_id.as_deref(), Some("req_2"));
  assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn retries_a_server_error_on_a_get() {
  let delivered_email = json!({
      "id": "eml_1",
      "from": "hi@acme.dev",
      "to": ["ada@example.com"],
      "cc": [],
      "bcc": [],
      "subject": "Hi",
      "tags": [{ "name": "kind", "value": "receipt" }],
      "status": "delivered",
      "source": "api",
      "scheduled_at": null,
      "sent_at": "2026-10-10T09:00:00.000Z",
      "created_at": "2026-10-10T08:59:59.000Z"
  });
  let mock = start_mock(vec![
    reply_with(503, "retry-after: 0\r\n", "upstream down"),
    reply(200, delivered_email),
  ])
  .await;

  let email = mock.client().emails().get("eml_1").await.unwrap();

  assert_eq!(email.status, inboxjot::EmailStatus::Delivered);
  assert_eq!(email.source, inboxjot::EmailSource::Api);
  assert_eq!(email.tags[0].name, "kind");
  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn retries_a_get_after_a_dropped_connection() {
  let mock = start_mock(vec![None, reply(200, json!({ "data": [] }))]).await;

  let list = mock.client().emails().list_attachments("eml_1").await.unwrap();

  assert!(list.data.is_empty());
  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn retries_a_server_error_on_a_delete_without_a_key() {
  let mock = start_mock(vec![
    reply_with(503, "retry-after: 0\r\n", server_error()),
    reply(200, json!({ "status": "ok" })),
  ])
  .await;

  mock.client().topics().delete("top_1").await.unwrap();

  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn retries_a_delete_after_a_dropped_connection() {
  let deleted = json!({ "status": "ok" });
  let mock = start_mock(vec![None, reply(200, deleted)]).await;

  mock.client().contacts().delete("con_1").await.unwrap();

  assert_eq!(mock.requests().len(), 2);
}

#[test]
fn reads_the_error_names_added_to_the_api() {
  let names = [
    ("unsupported_media_type", ErrorName::UnsupportedMediaType),
    ("service_unavailable", ErrorName::ServiceUnavailable),
    ("precondition_failed", ErrorName::PreconditionFailed),
    ("some_new_error", ErrorName::Unknown),
  ];

  for (text, name) in names {
    assert_eq!(serde_json::from_value::<ErrorName>(json!(text)).unwrap(), name);
  }
}

#[test]
fn keeps_the_api_key_out_of_debug_output() {
  let builder = Inboxjot::builder("ibx_secret");
  assert!(!format!("{builder:?}").contains("ibx_secret"));
  assert!(!format!("{:?}", builder.build()).contains("ibx_secret"));
}

#[tokio::test]
async fn maps_a_validation_error() {
  let validation_error = json!({
      "name": "validation_error",
      "status": 400,
      "message": "Invalid address: nope",
      "errors": [{ "message": "Invalid address: nope", "location": "to" }],
      "request_id": "req_3"
  });
  let mock = start_mock(vec![reply(400, validation_error)]).await;

  let error = mock.client().emails().send(&welcome_email()).await.unwrap_err();
  let Error::Api(error) = error else {
    panic!("expected an API error");
  };

  assert_eq!(error.name, ErrorName::ValidationError);
  assert_eq!(error.status, 400);
  assert_eq!(error.errors[0].location, "to");
  assert_eq!(error.to_string(), "Invalid address: nope (400 ValidationError)");
}

#[tokio::test]
async fn maps_an_error_body_that_is_not_json() {
  let mock = start_mock(vec![reply(502, "Bad Gateway")]).await;

  let error = mock.client().emails().send(&welcome_email()).await.unwrap_err();
  let Error::Api(error) = error else {
    panic!("expected an API error");
  };

  assert_eq!(error.name, ErrorName::Unknown);
  assert_eq!(error.status, 502);
  assert_eq!(error.message, "Bad Gateway");
}

#[tokio::test]
async fn updates_a_contact_by_email_and_clears_a_field() {
  let updated_contact = json!({
      "id": "con_1",
      "email": "ada+news@example.com",
      "first_name": "Ada",
      "last_name": null,
      "status": "subscribed",
      "language": "en",
      "timezone": "Asia/Dhaka",
      "properties": {},
      "segments": [],
      "topics": [{
          "id": "top_1",
          "name": "News",
          "status": "subscribed",
          "subscribed": true
      }],
      "brands": [{
          "id": "brd_1",
          "name": "Pine",
          "status": "unsubscribed",
          "paused_until": null,
          "unsubscribed_at": "2026-10-10T09:00:00.000Z",
          "unsubscribe_source": "team"
      }],
      "created_at": "2026-10-10T09:00:00.000Z",
      "updated_at": "2026-10-10T09:00:00.000Z"
  });
  let mock = start_mock(vec![reply(200, updated_contact)]).await;

  let topic = inboxjot::TopicChoice {
    id: "top_1".into(),
    status: inboxjot::TopicStatus::Subscribed,
  };
  let brand = inboxjot::BrandChoice {
    id: "brd_1".into(),
    status: inboxjot::BrandStatus::Unsubscribed,
  };
  let update = UpdateContact {
    first_name: Some(Some("Ada".into())),
    last_name: Some(None),
    timezone: Some(None),
    topics: Some(vec![topic]),
    brands: Some(vec![brand]),
    ..UpdateContact::default()
  };

  let contact = mock
    .client()
    .contacts()
    .update("ada+news@example.com", &update)
    .await
    .unwrap();
  assert_eq!(contact.first_name.as_deref(), Some("Ada"));
  assert_eq!(contact.timezone.as_deref(), Some("Asia/Dhaka"));
  assert_eq!(contact.created_at, "2026-10-10T09:00:00.000Z");
  assert_eq!(contact.topics[0].status, Some(inboxjot::ContactStatus::Subscribed));
  assert_eq!(contact.brands[0].status, inboxjot::ContactStatus::Unsubscribed);

  let request = &mock.requests()[0];
  assert_eq!(request.method, "PATCH");
  assert_eq!(request.path, "/v1/contacts/ada%2Bnews@example.com");
  assert_eq!(
    request.json(),
    json!({
        "first_name": "Ada",
        "last_name": null,
        "timezone": null,
        "topics": [{ "id": "top_1", "status": "subscribed" }],
        "brands": [{ "id": "brd_1", "status": "unsubscribed" }]
    })
  );
}

#[tokio::test]
async fn lists_emails_with_query_params() {
  let email_page = json!({
      "data": [{
          "id": "eml_1",
          "from": "hi@acme.dev",
          "to": ["ada@example.com"],
          "cc": [],
          "bcc": [],
          "subject": "Hi",
          "tags": [],
          "status": "sent",
          "source": "campaign",
          "scheduled_at": null,
          "sent_at": "2026-10-10T09:00:00.000Z",
          "created_at": "2026-10-10T08:59:59.000Z"
      }],
      "next_cursor": "cur_2",
      "prev_cursor": null
  });
  let mock = start_mock(vec![reply(200, email_page)]).await;

  let params = inboxjot::ListEmails {
    status_op: Some(inboxjot::EmailStatusOp::Not),
    source: Some(inboxjot::EmailSource::Campaign),
    sort: Some(inboxjot::EmailSort::To),
    direction: Some(inboxjot::SortDirection::Desc),
    per_page: Some(10),
    ..inboxjot::ListEmails::default()
  };

  let page = mock.client().emails().list(&params).await.unwrap();
  assert_eq!(page.data[0].source, inboxjot::EmailSource::Campaign);
  assert_eq!(page.next_cursor.as_deref(), Some("cur_2"));

  let request = &mock.requests()[0];
  assert_eq!(request.method, "GET");
  assert_eq!(
    request.path,
    "/v1/emails?status_op=not&source=campaign&sort=to&direction=desc&per_page=10"
  );
}

#[tokio::test]
async fn lists_contacts_with_query_params() {
  let contact_page = json!({
      "data": [{
          "id": "con_1",
          "email": "ada@example.com",
          "first_name": "Ada",
          "last_name": null,
          "properties": {},
          "status": "subscribed",
          "is_suppressed": false,
          "segments": [{ "id": "seg_1", "name": "Beta" }],
          "last_activity": { "type": "opened", "at": "2026-10-10T09:00:00.000Z" },
          "created_at": "2026-10-10T09:00:00.000Z"
      }],
      "total": 1,
      "next_cursor": null,
      "prev_cursor": null
  });
  let mock = start_mock(vec![reply(200, contact_page)]).await;

  let params = inboxjot::ListContacts {
    sort: Some(inboxjot::ContactSort::LastActivity),
    status: Some(inboxjot::ContactStatus::Subscribed),
    segment_id: Some("seg_1".into()),
    ..inboxjot::ListContacts::default()
  };

  let page = mock.client().contacts().list(&params).await.unwrap();
  assert_eq!(page.total, 1);
  assert_eq!(page.data[0].segments[0].name, "Beta");
  assert_eq!(page.data[0].last_activity.as_ref().unwrap().kind, "opened");

  let request = &mock.requests()[0];
  assert_eq!(request.method, "GET");
  assert_eq!(
    request.path,
    "/v1/contacts?sort=last_activity&status=subscribed&segment_id=seg_1"
  );
}

#[tokio::test]
async fn lists_the_events_of_a_contact() {
  let event_page = json!({
      "data": [{
          "id": "8f2c1a9b4d7e6f30",
          "event": "order.completed",
          "properties": { "order_id": "4821", "total": 49 },
          "source": "api",
          "occurred_at": "2026-11-14T09:30:00.000Z"
      }],
      "prev_cursor": null,
      "next_cursor": "cur_2"
  });
  let mock = start_mock(vec![reply(200, event_page)]).await;

  let params = inboxjot::ListContactEvents {
    event: Some("order.completed".into()),
    per_page: Some(10),
    ..Default::default()
  };

  let client = mock.client();
  let page = client
    .contacts()
    .list_events("ada+news@example.com", &params)
    .await
    .unwrap();
  assert_eq!(page.data[0].event, "order.completed");
  assert_eq!(page.data[0].properties["total"], 49);
  assert_eq!(page.data[0].source, "api");
  assert_eq!(page.next_cursor.as_deref(), Some("cur_2"));
  assert_eq!(page.prev_cursor, None);

  let request = &mock.requests()[0];
  assert_eq!(request.method, "GET");
  assert_eq!(
    request.path,
    "/v1/contacts/ada%2Bnews@example.com/events?event=order.completed&per_page=10"
  );
}

#[tokio::test]
async fn lists_the_events_of_an_email() {
  let event_list = json!({
      "data": [
          {
              "event_id": "V1StGXR8_Z5jdHi6",
              "type": "delivered",
              "recipient": "ada@example.com",
              "occurred_at": AT,
              "user_agent": "",
              "ip_address": "",
              "client": "",
              "browser": "",
              "os": "",
              "device_type": "",
              "device": "",
              "country_code": "",
              "country": "",
              "region": "",
              "city": "",
              "latitude": null,
              "longitude": null,
              "link": "",
              "bounce_type": "",
              "bounce_sub": "",
              "smtp_response": "250 2.0.0 OK",
              "remote_mta_ip": "203.0.113.25",
              "processing_time_ms": 812,
              "diagnostic_code": "",
              "error_message": ""
          },
          {
              "event_id": "V1StGXR8_Z5jdHi7",
              "type": "clicked",
              "recipient": "ada@example.com",
              "occurred_at": AT,
              "user_agent": "Mozilla/5.0",
              "ip_address": "203.0.113.7",
              "client": "Gmail",
              "browser": "Chrome",
              "os": "macOS",
              "device_type": "desktop",
              "device": "Mac",
              "country_code": "DE",
              "country": "Germany",
              "region": "Berlin",
              "city": "Berlin",
              "latitude": 52.52,
              "longitude": 13.405,
              "link": "https://acme.dev/pricing",
              "bounce_type": "",
              "bounce_sub": "",
              "smtp_response": "",
              "remote_mta_ip": "",
              "processing_time_ms": 0,
              "diagnostic_code": "",
              "error_message": ""
          }
      ]
  });
  let mock = start_mock(vec![reply(200, event_list)]).await;

  let events = mock.client().emails().list_events("eml_1").await.unwrap();
  assert_eq!(events.data.len(), 2);
  assert_eq!(events.data[0].kind, "delivered");
  assert_eq!(events.data[0].smtp_response, "250 2.0.0 OK");
  assert_eq!(events.data[0].processing_time_ms, 812);
  assert_eq!(events.data[0].latitude, None);
  assert_eq!(events.data[1].kind, "clicked");
  assert_eq!(events.data[1].link, "https://acme.dev/pricing");
  assert_eq!(events.data[1].latitude, Some(52.52));
  assert_eq!(events.data[1].longitude, Some(13.405));

  assert_routes(&mock, &[("GET", "/v1/emails/eml_1/events")]);
}

#[tokio::test]
async fn reschedules_an_email() {
  let body = json!({ "id": "eml_1", "scheduled_at": AT });
  let mock = start_mock(vec![reply(200, body)]).await;

  let update = UpdateEmail { scheduled_at: AT.into() };
  mock.client().emails().update("eml_1", &update).await.unwrap();

  let request = &mock.requests()[0];
  assert_eq!(request.method, "PATCH");
  assert_eq!(request.path, "/v1/emails/eml_1");
  assert_eq!(request.body, format!(r#"{{"scheduled_at":"{AT}"}}"#));
}

#[tokio::test]
async fn erases_a_contact() {
  let mock = start_mock(vec![reply(202, json!({ "status": "queued" }))]).await;

  let erasure = EraseContact { email: "ada@example.com".into() };
  let erased = mock.client().contacts().erase(&erasure).await.unwrap();
  assert_eq!(erased.status, ErasureStatus::Queued);

  let request = &mock.requests()[0];
  assert_eq!(request.method, "POST");
  assert_eq!(request.path, "/v1/contacts/erase");
  assert_eq!(request.json(), json!({ "email": "ada@example.com" }));
}

const AT: &str = "2026-10-21T09:00:00.000Z";

fn replies(bodies: Vec<Value>) -> Vec<Option<Reply>> {
  bodies.into_iter().map(|body| reply(200, body)).collect()
}

fn assert_routes(mock: &Mock, expected: &[(&str, &str)]) {
  let requests = mock.requests();
  let actual: Vec<(&str, &str)> = requests
    .iter()
    .map(|request| (request.method.as_str(), request.path.as_str()))
    .collect();

  assert_eq!(actual, expected);
}

fn status_ok() -> Value {
  json!({ "status": "ok" })
}

fn version() -> Value {
  json!({
      "id": "ver_1",
      "reason": "manual",
      "name": null,
      "editors": [{ "kind": "api", "id": "key_1", "name": "CI key" }],
      "created_at": AT
  })
}

fn version_page() -> Value {
  json!({ "data": [version()], "total": 1, "prev_cursor": null, "next_cursor": null })
}

fn version_detail() -> Value {
  json!({
      "id": "ver_1",
      "reason": "published",
      "name": "Launch",
      "editors": [],
      "from": "Acme <hi@acme.dev>",
      "reply_to": null,
      "subject": "Hi",
      "preheader": "",
      "editor": "html",
      "html": "<p>Hi</p>",
      "text": "Hi",
      "text_mode": "custom",
      "content": { "type": "doc", "content": [] },
      "created_at": AT
  })
}

fn campaign() -> Value {
  json!({
      "id": "cpg_1",
      "name": "October",
      "status": "draft",
      "from": "Acme <hi@acme.dev>",
      "reply_to": null,
      "subject": "News",
      "preheader": "",
      "editor": "visual",
      "html": null,
      "text": null,
      "text_mode": "generated",
      "template_id": null,
      "template": null,
      "include_segment_ids": ["seg_1"],
      "include_segments": [{ "id": "seg_1", "name": "Customers" }],
      "exclude_segment_ids": [],
      "exclude_segments": [],
      "topic_id": "top_1",
      "topic": null,
      "audience_count": null,
      "queued_count": 0,
      "skipped_count": 0,
      "paused_reason": null,
      "failure_reason": null,
      "scheduled_at": null,
      "started_at": null,
      "completed_at": null,
      "send_in_contact_time_zone": false,
      "local_send_at": null,
      "time_zone": null,
      "ab_test": null,
      "ab_winner": null,
      "gradual": null,
      "utm": null,
      "created_at": AT,
      "updated_at": AT
  })
}

fn campaign_with_options() -> Value {
  let mut campaign = campaign();
  let options = json!({
      "status": "paused",
      "paused_reason": "bounce_rate",
      "editor": "html",
      "text_mode": "custom",
      "send_in_contact_time_zone": true,
      "local_send_at": "2026-10-22T09:00",
      "time_zone": "America/New_York",
      "ab_test": {
          "mode": "split",
          "test_percent": 20,
          "test_minutes": 240,
          "b": {
              "subject": "October news",
              "preheader": "Three fixes",
              "editor": "html",
              "html": "<p>Hi</p>",
              "text": null,
              "text_mode": "generated"
          }
      },
      "ab_winner": "b",
      "gradual": { "first_day": 50, "growth": "1.5x", "restart_offset": 0 },
      "utm": { "source": "inboxjot", "medium": "email", "campaign": "october" }
  });
  campaign
    .as_object_mut()
    .unwrap()
    .extend(options.as_object().unwrap().clone());

  campaign
}

fn campaign_page() -> Value {
  let item = json!({
      "id": "cpg_1",
      "name": "October",
      "status": "paused",
      "subject": "News",
      "include_segments": [],
      "exclude_segments": [],
      "topic": null,
      "audience_count": null,
      "queued_count": 3,
      "skipped_count": 1,
      "paused_reason": "daily_limit",
      "scheduled_at": null,
      "started_at": AT,
      "completed_at": null,
      "created_at": AT,
      "updated_at": AT,
      "stats": null
  });

  json!({ "data": [item], "prev_cursor": null, "next_cursor": "cur_2" })
}

fn ab_test_report() -> Value {
  json!({
      "mode": "winner",
      "test_percent": 20,
      "test_minutes": 240,
      "ends_at": AT,
      "winner": "b",
      "is_significant": true,
      "a": {
          "subject": "News",
          "preheader": "",
          "html": null,
          "sent": 1204,
          "delivered": 1198,
          "opened": 402,
          "clicked": 31
      },
      "b": {
          "subject": "October news",
          "preheader": "Three fixes",
          "html": "<p>Hi</p>",
          "sent": 1210,
          "delivered": 1203,
          "opened": 455,
          "clicked": 58
      }
  })
}

#[tokio::test]
async fn maps_campaign_methods_to_routes() {
  let mock = start_mock(replies(vec![
    campaign_page(),
    campaign(),
    campaign(),
    campaign(),
    status_ok(),
    campaign(),
    campaign(),
    campaign(),
    json!({ "ids": ["eml_1"] }),
    json!({ "ids": ["eml_2"] }),
    version_page(),
    version(),
    version_detail(),
    version(),
    campaign(),
    campaign(),
    campaign(),
    ab_test_report(),
    campaign(),
  ]))
  .await;

  let client = mock.client();
  let campaigns = client.campaigns();
  let input = inboxjot::CampaignInput::default();
  let versions = inboxjot::ListVersions {
    filter: Some(inboxjot::VersionFilter::Saved),
    ..Default::default()
  };
  let test = SendTestCampaign {
    to: vec!["ada@example.com".into()],
    ..Default::default()
  };
  let test_b = SendTestCampaign {
    to: vec!["ada@example.com".into()],
    variant: Some(inboxjot::CampaignVariant::B),
  };
  let params = inboxjot::ListCampaigns {
    status: Some("draft,sent".into()),
    sort: Some(inboxjot::CampaignSort::Name),
    ..Default::default()
  };

  campaigns.list(&params).await.unwrap();
  campaigns.create(&input).await.unwrap();
  campaigns.get("cpg_1").await.unwrap();
  campaigns.update("cpg_1", &input).await.unwrap();
  campaigns.delete("cpg_1").await.unwrap();
  campaigns.send("cpg_1", &SendCampaign::default()).await.unwrap();
  let scheduled = SendCampaign {
    scheduled_at: Some(AT.into()),
    ..Default::default()
  };
  campaigns.send("cpg_1", &scheduled).await.unwrap();
  campaigns.cancel("cpg_1").await.unwrap();
  campaigns.send_test("cpg_1", &test).await.unwrap();
  campaigns.send_test("cpg_1", &test_b).await.unwrap();
  campaigns.list_versions("cpg_1", &versions).await.unwrap();
  let version = CreateVersion { name: "Launch".into() };
  campaigns.create_version("cpg_1", &version).await.unwrap();
  campaigns.get_version("cpg_1", "ver_1").await.unwrap();
  let unnamed = UpdateVersion::default();
  campaigns.update_version("cpg_1", "ver_1", &unnamed).await.unwrap();
  campaigns.restore_version("cpg_1", "ver_1").await.unwrap();
  campaigns.pause("cpg_1").await.unwrap();
  campaigns.resume("cpg_1").await.unwrap();
  let report = campaigns.get_ab_test("cpg_1").await.unwrap();
  assert_eq!(report.b.clicked, 58);
  let winner = inboxjot::PickAbTestWinner { variant: inboxjot::CampaignVariant::B };
  campaigns.pick_ab_test_winner("cpg_1", &winner).await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/campaigns?status=draft%2Csent&sort=name"),
      ("POST", "/v1/campaigns"),
      ("GET", "/v1/campaigns/cpg_1"),
      ("PATCH", "/v1/campaigns/cpg_1"),
      ("DELETE", "/v1/campaigns/cpg_1"),
      ("POST", "/v1/campaigns/cpg_1/send"),
      ("POST", "/v1/campaigns/cpg_1/send"),
      ("POST", "/v1/campaigns/cpg_1/cancel"),
      ("POST", "/v1/campaigns/cpg_1/test"),
      ("POST", "/v1/campaigns/cpg_1/test"),
      ("GET", "/v1/campaigns/cpg_1/versions?filter=saved"),
      ("POST", "/v1/campaigns/cpg_1/versions"),
      ("GET", "/v1/campaigns/cpg_1/versions/ver_1"),
      ("PATCH", "/v1/campaigns/cpg_1/versions/ver_1"),
      ("POST", "/v1/campaigns/cpg_1/versions/ver_1/restore"),
      ("POST", "/v1/campaigns/cpg_1/pause"),
      ("POST", "/v1/campaigns/cpg_1/resume"),
      ("GET", "/v1/campaigns/cpg_1/ab-test"),
      ("POST", "/v1/campaigns/cpg_1/ab-test/winner"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[5].body, "{}");
  assert_eq!(requests[6].json(), json!({ "scheduled_at": AT }));
  assert_eq!(requests[8].json(), json!({ "to": ["ada@example.com"] }));
  assert_eq!(requests[9].json(), json!({ "to": ["ada@example.com"], "variant": "b" }));
  assert_eq!(requests[11].json(), json!({ "name": "Launch" }));
  assert_eq!(requests[11].body, r#"{"name":"Launch"}"#);
  assert_eq!(requests[13].body, r#"{"name":null}"#);
  assert_eq!(requests[15].body, "");
  assert_eq!(requests[16].body, "");
  assert_eq!(requests[18].json(), json!({ "variant": "b" }));
}

#[tokio::test]
async fn sends_campaign_content_options() {
  let mock = start_mock(replies(vec![campaign(), campaign()])).await;

  let client = mock.client();
  let campaigns = client.campaigns();
  let create = inboxjot::CampaignInput {
    editor: Some(inboxjot::EmailEditor::Html),
    html: Some("<p>Hi</p>".into()),
    text: Some(Some("Hi".into())),
    ab_test: Some(Some(inboxjot::AbTestInput {
      mode: Some(inboxjot::AbTestMode::Winner),
      test_percent: Some(20),
      b: Some(inboxjot::AbTestVariantInput {
        subject: Some("October news".into()),
        text: Some(None),
        ..Default::default()
      }),
      ..Default::default()
    })),
    utm: Some(Some(inboxjot::UtmInput {
      campaign: Some("october".into()),
      ..Default::default()
    })),
    ..Default::default()
  };
  let clear = inboxjot::CampaignInput {
    text: Some(None),
    ab_test: Some(None),
    utm: Some(None),
    ..Default::default()
  };

  campaigns.create(&create).await.unwrap();
  campaigns.update("cpg_1", &clear).await.unwrap();

  let requests = mock.requests();
  assert_eq!(
    requests[0].json(),
    json!({
        "editor": "html",
        "html": "<p>Hi</p>",
        "text": "Hi",
        "ab_test": {
            "mode": "winner",
            "test_percent": 20,
            "b": { "subject": "October news", "text": null }
        },
        "utm": { "campaign": "october" }
    })
  );
  assert_eq!(requests[1].json(), json!({ "text": null, "ab_test": null, "utm": null }));
}

#[tokio::test]
async fn sends_campaign_send_options() {
  let mock = start_mock(replies(vec![campaign(), campaign()])).await;

  let client = mock.client();
  let campaigns = client.campaigns();
  let gradual = SendCampaign {
    gradual: Some(inboxjot::GradualSendInput {
      first_day: 50,
      growth: inboxjot::GradualGrowth::OneAndHalf,
    }),
    ab_test: Some(inboxjot::SendAbTest {
      mode: Some(inboxjot::AbTestMode::Split),
      ..Default::default()
    }),
    ..Default::default()
  };
  let local = SendCampaign {
    scheduled_at: Some("2026-10-22T09:00".into()),
    send_in_contact_time_zone: Some(true),
    time_zone: Some("America/New_York".into()),
    ab_test: Some(inboxjot::SendAbTest {
      mode: Some(inboxjot::AbTestMode::Winner),
      test_percent: Some(20),
      test_minutes: Some(240),
    }),
    ..Default::default()
  };

  campaigns.send("cpg_1", &gradual).await.unwrap();
  campaigns.send("cpg_1", &local).await.unwrap();

  let requests = mock.requests();
  assert_eq!(
    requests[0].json(),
    json!({
        "gradual": { "first_day": 50, "growth": "1.5x" },
        "ab_test": { "mode": "split" }
    })
  );
  assert_eq!(
    requests[1].json(),
    json!({
        "scheduled_at": "2026-10-22T09:00",
        "send_in_contact_time_zone": true,
        "time_zone": "America/New_York",
        "ab_test": { "mode": "winner", "test_percent": 20, "test_minutes": 240 }
    })
  );
}

#[tokio::test]
async fn sends_the_variant_of_campaign_versions() {
  let mock = start_mock(replies(vec![
    version_page(),
    version(),
    version_detail(),
    version(),
    campaign(),
  ]))
  .await;

  let client = mock.client();
  let campaigns = client.campaigns().variant(inboxjot::CampaignVariant::B);
  let versions = inboxjot::ListVersions {
    filter: Some(inboxjot::VersionFilter::Saved),
    per_page: Some(10),
    ..Default::default()
  };

  campaigns.list_versions("cpg_1", &versions).await.unwrap();
  let version = CreateVersion { name: "Launch".into() };
  campaigns.create_version("cpg_1", &version).await.unwrap();
  campaigns.get_version("cpg_1", "ver_1").await.unwrap();
  let named = UpdateVersion { name: Some("Launch".into()) };
  campaigns.update_version("cpg_1", "ver_1", &named).await.unwrap();
  campaigns.restore_version("cpg_1", "ver_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/campaigns/cpg_1/versions?variant=b&filter=saved&per_page=10"),
      ("POST", "/v1/campaigns/cpg_1/versions?variant=b"),
      ("GET", "/v1/campaigns/cpg_1/versions/ver_1?variant=b"),
      ("PATCH", "/v1/campaigns/cpg_1/versions/ver_1?variant=b"),
      ("POST", "/v1/campaigns/cpg_1/versions/ver_1/restore?variant=b"),
    ],
  );
}

#[test]
fn decodes_campaigns() {
  let campaign: inboxjot::Campaign = serde_json::from_value(campaign()).unwrap();
  assert_eq!(campaign.status, inboxjot::CampaignStatus::Draft);
  assert_eq!(campaign.topic_id, "top_1");
  assert_eq!(campaign.html, None);
  assert_eq!(campaign.include_segments[0].name, "Customers");
  assert_eq!(campaign.editor, inboxjot::EmailEditor::Visual);
  assert_eq!(campaign.text_mode, inboxjot::TextMode::Generated);
  assert!(!campaign.send_in_contact_time_zone);
  assert_eq!(campaign.ab_test, None);
  assert_eq!(campaign.gradual, None);
  assert_eq!(campaign.utm, None);

  let campaign: inboxjot::Campaign =
    serde_json::from_value(campaign_with_options()).unwrap();
  assert_eq!(campaign.paused_reason, Some(inboxjot::CampaignPauseReason::BounceRate));
  assert_eq!(campaign.editor, inboxjot::EmailEditor::Html);
  assert_eq!(campaign.text_mode, inboxjot::TextMode::Custom);
  assert!(campaign.send_in_contact_time_zone);
  assert_eq!(campaign.local_send_at.as_deref(), Some("2026-10-22T09:00"));
  assert_eq!(campaign.time_zone.as_deref(), Some("America/New_York"));
  assert_eq!(campaign.ab_winner, Some(inboxjot::AbTestWinner::B));
  let ab_test = campaign.ab_test.unwrap();
  assert_eq!(ab_test.mode, inboxjot::AbTestMode::Split);
  assert_eq!(ab_test.b.subject, "October news");
  assert_eq!(ab_test.b.content, None);
  let gradual = campaign.gradual.unwrap();
  assert_eq!(gradual.first_day, 50);
  assert_eq!(gradual.growth, inboxjot::GradualGrowth::OneAndHalf);
  assert_eq!(campaign.utm.unwrap().campaign, "october");

  for (reason, expected) in [
    ("gradual", inboxjot::CampaignPauseReason::Gradual),
    ("complaint_rate", inboxjot::CampaignPauseReason::ComplaintRate),
    ("warmup", inboxjot::CampaignPauseReason::Unknown),
  ] {
    let reason: inboxjot::CampaignPauseReason =
      serde_json::from_value(json!(reason)).unwrap();
    assert_eq!(reason, expected);
  }

  let growth: inboxjot::GradualGrowth = serde_json::from_value(json!("3x")).unwrap();
  assert_eq!(growth, inboxjot::GradualGrowth::Unknown);
  let source: inboxjot::EmailSource = serde_json::from_value(json!("forward")).unwrap();
  assert_eq!(source, inboxjot::EmailSource::Forward);

  let page: inboxjot::CampaignPage = serde_json::from_value(campaign_page()).unwrap();
  assert_eq!(page.data[0].paused_reason, Some(inboxjot::CampaignPauseReason::DailyLimit));
  assert_eq!(page.data[0].stats, None);

  let mut new_status = self::campaign();
  new_status["status"] = json!("archived");
  let campaign: inboxjot::Campaign = serde_json::from_value(new_status).unwrap();
  assert_eq!(campaign.status, inboxjot::CampaignStatus::Unknown);

  let page: inboxjot::DocumentVersionPage =
    serde_json::from_value(version_page()).unwrap();
  assert_eq!(page.data[0].reason, inboxjot::DocumentVersionReason::Manual);
  assert_eq!(page.data[0].editors[0].kind, inboxjot::DocumentVersionEditorKind::Api);

  let detail: inboxjot::DocumentVersionDetail =
    serde_json::from_value(version_detail()).unwrap();
  assert_eq!(detail.name.as_deref(), Some("Launch"));
  assert_eq!(detail.reply_to, None);
  assert_eq!(detail.editor, inboxjot::EmailEditor::Html);
  assert_eq!(detail.text_mode, inboxjot::TextMode::Custom);

  let report: inboxjot::AbTestReport = serde_json::from_value(ab_test_report()).unwrap();
  assert_eq!(report.mode, inboxjot::AbTestMode::Winner);
  assert_eq!(report.test_minutes, 240);
  assert_eq!(report.ends_at.as_deref(), Some(AT));
  assert_eq!(report.winner, Some(inboxjot::AbTestWinner::B));
  assert!(report.is_significant);
  assert_eq!(report.a.html, None);
  assert_eq!(report.b.subject, "October news");

  let mut running = ab_test_report();
  running["mode"] = json!("multi");
  running["ends_at"] = json!(null);
  running["winner"] = json!(null);
  let report: inboxjot::AbTestReport = serde_json::from_value(running).unwrap();
  assert_eq!(report.mode, inboxjot::AbTestMode::Unknown);
  assert_eq!(report.ends_at, None);
  assert_eq!(report.winner, None);

  let mut new_winner = ab_test_report();
  new_winner["winner"] = json!("c");
  let report: inboxjot::AbTestReport = serde_json::from_value(new_winner).unwrap();
  assert_eq!(report.winner, Some(inboxjot::AbTestWinner::Unknown));
}

fn template() -> Value {
  json!({
      "id": "tpl_1",
      "name": "Welcome",
      "alias": "welcome-email",
      "from": "Acme <hi@acme.dev>",
      "reply_to": null,
      "subject": "Welcome",
      "preheader": "",
      "editor": "html",
      "html": "<p>Hi</p>",
      "text": "Hi",
      "text_mode": "generated",
      "published_version_id": null,
      "has_unpublished_changes": true,
      "created_at": AT,
      "updated_at": AT,
      "etag": "\"v1\""
  })
}

fn template_page() -> Value {
  let item = json!({
      "id": "tpl_1",
      "name": "Welcome",
      "alias": "welcome-email",
      "from": "Acme <hi@acme.dev>",
      "subject": "Welcome",
      "preheader": "",
      "stats": { "sent": 10, "opened": 5, "clicked": 2 },
      "used_in": { "count": 0, "first": null },
      "created_at": AT,
      "updated_at": AT
  });

  json!({ "data": [item], "prev_cursor": null, "next_cursor": null })
}

#[tokio::test]
async fn maps_template_methods_to_routes() {
  let mock = start_mock(replies(vec![
    template_page(),
    template(),
    template(),
    template(),
    status_ok(),
    template(),
    version_page(),
    version(),
    version_detail(),
    version(),
    template(),
  ]))
  .await;

  let client = mock.client();
  let templates = client.templates();
  let versions = inboxjot::ListVersions::default();
  let create = inboxjot::CreateTemplate {
    name: "Welcome".into(),
    alias: Some("welcome-email".into()),
    editor: Some(inboxjot::EmailEditor::Html),
    html: Some("<p>Hi</p>".into()),
    text: Some(None),
    ..Default::default()
  };
  let update = inboxjot::UpdateTemplate { reply_to: Some(None), ..Default::default() };
  let params = inboxjot::ListTemplates {
    sort: Some(inboxjot::TemplateSort::Updated),
    ..Default::default()
  };

  templates.list(&params).await.unwrap();
  templates.create(&create).await.unwrap();
  templates.get("welcome-email").await.unwrap();
  templates.update("tpl_1", &update).await.unwrap();
  templates.delete("tpl_1").await.unwrap();
  templates.publish("tpl_1").await.unwrap();
  templates.list_versions("tpl_1", &versions).await.unwrap();
  let version = CreateVersion { name: "Launch".into() };
  templates.create_version("tpl_1", &version).await.unwrap();
  templates.get_version("tpl_1", "ver_1").await.unwrap();
  let named = UpdateVersion { name: Some("Final".into()) };
  templates.update_version("tpl_1", "ver_1", &named).await.unwrap();
  templates.restore_version("tpl_1", "ver_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/templates?sort=updated"),
      ("POST", "/v1/templates"),
      ("GET", "/v1/templates/welcome-email"),
      ("PATCH", "/v1/templates/tpl_1"),
      ("DELETE", "/v1/templates/tpl_1"),
      ("POST", "/v1/templates/tpl_1/publish"),
      ("GET", "/v1/templates/tpl_1/versions"),
      ("POST", "/v1/templates/tpl_1/versions"),
      ("GET", "/v1/templates/tpl_1/versions/ver_1"),
      ("PATCH", "/v1/templates/tpl_1/versions/ver_1"),
      ("POST", "/v1/templates/tpl_1/versions/ver_1/restore"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
      "name": "Welcome",
      "alias": "welcome-email",
      "editor": "html",
      "html": "<p>Hi</p>",
      "text": null
    })
  );
  assert_eq!(requests[3].json(), json!({ "reply_to": null }));
  assert_eq!(requests[3].header("if-match"), None);
  assert_eq!(requests[9].json(), json!({ "name": "Final" }));
}

#[tokio::test]
async fn sends_if_match_and_does_not_retry_a_stale_update() {
  let body = json!({
    "name": "precondition_failed",
    "status": 412,
    "message": "The template changed after the version in If-Match.",
    "errors": []
  });
  let mock = start_mock(vec![reply(412, body)]).await;

  let client = mock.client();
  let update =
    inboxjot::UpdateTemplate { subject: Some("Hi".into()), ..Default::default() };
  let error = client
    .templates()
    .idempotency_key("k1")
    .if_match("\"v1\"")
    .update("tpl_1", &update)
    .await
    .unwrap_err();

  let Error::Api(error) = error else { panic!("expected an API error, got {error:?}") };
  assert_eq!(error.name, ErrorName::PreconditionFailed);
  let requests = mock.requests();
  assert_eq!(requests.len(), 1);
  assert_eq!(requests[0].header("if-match"), Some("\"v1\""));
  assert_eq!(requests[0].header("idempotency-key"), Some("k1"));
}

#[test]
fn decodes_templates() {
  let template: inboxjot::Template = serde_json::from_value(template()).unwrap();
  assert_eq!(template.published_version_id, None);
  assert_eq!(template.alias.as_deref(), Some("welcome-email"));
  assert!(template.has_unpublished_changes);
  assert_eq!(template.editor, inboxjot::EmailEditor::Html);
  assert_eq!(template.text_mode, inboxjot::TextMode::Generated);
  assert_eq!(template.etag, "\"v1\"");

  let page: inboxjot::TemplatePage = serde_json::from_value(template_page()).unwrap();
  assert_eq!(page.data[0].stats.sent, 10);
  assert_eq!(page.data[0].alias.as_deref(), Some("welcome-email"));
  assert_eq!(page.data[0].used_in.first, None);
}

fn domain() -> Value {
  json!({
      "id": "dom_1",
      "name": "acme.dev",
      "mail_from_domain": "send.acme.dev",
      "status": "pending",
      "records": [
          {
              "kind": "dkim",
              "type": "TXT",
              "name": "inboxjot._domainkey.acme.dev",
              "value": "v=DKIM1",
              "status": "pending"
          },
          {
              "kind": "return_path",
              "type": "MX",
              "name": "send.acme.dev",
              "value": "feedback.example.com",
              "priority": 10,
              "status": "temporary_failure"
          }
      ],
      "region": "us-east-1",
      "tls_policy": "optional",
      "receiving_enabled": false,
      "receiving_target": "subdomain",
      "receiving_status": "not_started",
      "receiving_found_mx": null,
      "receiving_checked_at": null,
      "receiving_verified_at": null,
      "open_tracking": true,
      "click_tracking": true,
      "tracking_domain": null,
      "tracking_status": "not_started",
      "tracking_records": [],
      "tracking_verified_at": null,
      "mailing_address": null,
      "verified_at": null,
      "created_at": AT,
      "updated_at": AT,
      "sent_last_30_days": 0,
      "bounced_last_30_days": 0,
      "is_default": true,
      "receiving": { "host": "inbound.acme.dev", "mx": "mx.aws", "shared_address": null }
  })
}

fn domain_page() -> Value {
  let item = json!({
      "id": "dom_1",
      "name": "acme.dev",
      "status": "verified",
      "pending_record_kinds": ["dmarc"],
      "region": "us-east-1",
      "is_default": true,
      "open_tracking": true,
      "click_tracking": false,
      "sent_last_30_days": 48210,
      "receiving_enabled": true,
      "receiving_host": "inbound.acme.dev",
      "receiving_mx": "mx.aws",
      "receiving_status": "pending",
      "verified_at": null,
      "created_at": AT
  });

  json!({ "data": [item], "prev_cursor": null, "next_cursor": null })
}

#[tokio::test]
async fn maps_domain_methods_to_routes() {
  let mock =
    start_mock(replies(vec![domain_page(), domain(), domain(), status_ok(), domain()]))
      .await;

  let client = mock.client();
  let domains = client.domains();
  let params = inboxjot::PageParams { per_page: Some(2), ..Default::default() };
  let create = inboxjot::CreateDomain { name: "acme.dev".into(), ..Default::default() };

  domains.list(&params).await.unwrap();
  domains.create(&create).await.unwrap();
  domains.get("dom_1").await.unwrap();
  domains.delete("dom_1").await.unwrap();
  domains.verify("dom_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/domains?per_page=2"),
      ("POST", "/v1/domains"),
      ("GET", "/v1/domains/dom_1"),
      ("DELETE", "/v1/domains/dom_1"),
      ("POST", "/v1/domains/dom_1/verify"),
    ],
  );
  assert_eq!(mock.requests()[1].json(), json!({ "name": "acme.dev" }));
}

#[test]
fn decodes_domains() {
  let domain: inboxjot::Domain = serde_json::from_value(domain()).unwrap();
  assert_eq!(domain.records[0].priority, None);
  assert_eq!(domain.records[1].priority, Some(10));
  assert_eq!(domain.records[1].record_type, "MX");
  assert_eq!(domain.records[1].status, inboxjot::DomainStatus::TemporaryFailure);
  assert_eq!(domain.tracking_status, inboxjot::TrackingStatus::NotStarted);
  assert_eq!(domain.receiving.shared_address, None);

  let page: inboxjot::DomainPage = serde_json::from_value(domain_page()).unwrap();
  assert_eq!(page.data[0].pending_record_kinds, [inboxjot::RecordKind::Dmarc]);
  assert!(page.data[0].receiving_enabled);
  assert_eq!(page.data[0].receiving_host.as_deref(), Some("inbound.acme.dev"));
  assert_eq!(page.data[0].receiving_mx.as_deref(), Some("mx.aws"));
  assert_eq!(page.data[0].receiving_status, inboxjot::DomainStatus::Pending);
}

fn image() -> Value {
  json!({
      "id": "img_1",
      "file_name": "hero.png",
      "url": null,
      "content_type": "image/png",
      "size_bytes": 412_000,
      "width": 1200,
      "height": 630,
      "creator_name": null,
      "created_at": AT
  })
}

fn image_page() -> Value {
  json!({ "data": [image()], "total": 1, "prev_cursor": null, "next_cursor": null })
}

const PNG: [u8; 10] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2];

async fn start_upload_mock(put: Option<Reply>, create: Option<Reply>) -> Mock {
  start_mock_with(|url| {
    let target =
      json!({ "upload_url": format!("{url}/put?sig=1"), "key": "image-uploads/1" });
    vec![reply(200, target), put, create]
  })
  .await
}

#[tokio::test]
async fn uploads_an_image() {
  let mock = start_upload_mock(reply(200, ""), reply(201, image())).await;

  let upload = UploadImage {
    file: PNG.to_vec(),
    file_name: Some("logo.png".into()),
  };
  let image = mock.client().images().upload(&upload).await.unwrap();

  assert_eq!(image.id, "img_1");
  assert_routes(
    &mock,
    &[("POST", "/v1/images/presign"), ("PUT", "/put?sig=1"), ("POST", "/v1/images")],
  );

  let requests = mock.requests();
  assert_eq!(requests[0].json(), json!({ "content_type": "image/png", "size": 10 }));

  let put = &requests[1];
  assert_eq!(put.header("content-type"), Some("image/png"));
  assert_eq!(put.header("authorization"), None);
  assert_eq!(put.bytes, PNG);

  assert_eq!(
    requests[2].json(),
    json!({ "key": "image-uploads/1", "file_name": "logo.png" })
  );
}

#[tokio::test]
async fn detects_jpeg_and_gif() {
  let cases: [(&[u8], &str); 2] = [
    (&[0xFF, 0xD8, 0xFF, 0xE0], "image/jpeg"),
    (&[0x47, 0x49, 0x46, 0x38, 0x39, 0x61], "image/gif"),
  ];

  for (bytes, content_type) in cases {
    let mock = start_upload_mock(reply(200, ""), reply(201, image())).await;
    let upload = UploadImage { file: bytes.to_vec(), file_name: None };
    mock.client().images().upload(&upload).await.unwrap();

    let requests = mock.requests();
    assert_eq!(requests[0].json()["content_type"], content_type);
    assert_eq!(requests[1].header("content-type"), Some(content_type));
    assert_eq!(requests[2].json(), json!({ "key": "image-uploads/1" }));
  }
}

#[tokio::test]
async fn refuses_a_file_that_is_not_an_image() {
  let mock = start_mock(Vec::new()).await;

  let upload = UploadImage { file: vec![1, 2, 3], file_name: None };
  let error = mock.client().images().upload(&upload).await.unwrap_err();

  assert!(matches!(error, Error::UnsupportedImage));
  assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn refuses_an_idempotency_key_on_upload() {
  let mock = start_mock(Vec::new()).await;

  let client = mock.client();
  let upload = UploadImage { file: PNG.to_vec(), file_name: None };
  let error = client
    .images()
    .idempotency_key("k1")
    .upload(&upload)
    .await
    .unwrap_err();

  assert!(matches!(error, Error::UnsupportedIdempotencyKey));
  assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn fails_when_storage_rejects_the_upload() {
  let body = "<Error>SignatureDoesNotMatch</Error>";
  let mock = start_upload_mock(reply(403, body), None).await;

  let upload = UploadImage { file: PNG.to_vec(), file_name: None };
  let error = mock.client().images().upload(&upload).await.unwrap_err();

  let Error::Api(error) = error else { panic!("expected an API error, got {error:?}") };
  assert_eq!(error.status, 403);
  assert_eq!(error.message, "The image upload failed with status 403");
  assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn creates_an_upload_url_and_adds_the_image() {
  let target =
    json!({ "upload_url": "https://r2.example/put?sig=1", "key": "image-uploads/1" });
  let mock = start_mock(vec![reply(200, target), reply(201, image())]).await;

  let client = mock.client();
  let upload = inboxjot::CreateUploadUrl {
    content_type: inboxjot::ImageContentType::Jpeg,
    size: 412_000,
  };
  let target = client
    .images()
    .idempotency_key("k1")
    .create_upload_url(&upload)
    .await
    .unwrap();
  assert_eq!(target.upload_url, "https://r2.example/put?sig=1");
  assert_eq!(target.key, "image-uploads/1");

  let added = inboxjot::AddImage {
    key: target.key,
    file_name: Some("hero.jpg".into()),
  };
  let image = client.images().idempotency_key("k2").add(&added).await.unwrap();
  assert_eq!(image.id, "img_1");

  assert_routes(&mock, &[("POST", "/v1/images/presign"), ("POST", "/v1/images")]);

  let requests = mock.requests();
  assert_eq!(
    requests[0].json(),
    json!({ "content_type": "image/jpeg", "size": 412_000 })
  );
  assert_eq!(requests[0].header("idempotency-key"), Some("k1"));
  assert_eq!(
    requests[1].json(),
    json!({ "key": "image-uploads/1", "file_name": "hero.jpg" })
  );
  assert_eq!(requests[1].header("idempotency-key"), Some("k2"));
}

#[tokio::test]
async fn maps_image_methods_to_routes() {
  let mock = start_mock(replies(vec![image_page(), image(), status_ok()])).await;

  let client = mock.client();
  let images = client.images();
  let params = inboxjot::ListImages {
    kind: Some(inboxjot::ImageType::Png),
    ..Default::default()
  };

  images.list(&params).await.unwrap();
  images.get("img_1").await.unwrap();
  images.delete("img_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/images?type=png"),
      ("GET", "/v1/images/img_1"),
      ("DELETE", "/v1/images/img_1"),
    ],
  );
}

#[test]
fn decodes_images() {
  let page: inboxjot::ImagePage = serde_json::from_value(image_page()).unwrap();
  assert_eq!(page.total, 1);
  assert_eq!(page.data[0].url, None);
  assert_eq!(page.data[0].size_bytes, 412_000);
}

fn segment() -> Value {
  json!({
      "id": "seg_1",
      "name": "Active",
      "alias": "active",
      "description": null,
      "type": "dynamic",
      "conditions": {
          "match": "all",
          "rules": [
              { "field": "email", "operator": "is_set" },
              {
                  "field": "email.opened",
                  "operator": "at_least",
                  "value": { "count": 2, "days": 30 }
              },
              {
                  "match": "any",
                  "rules": [{
                      "field": "event.order.completed",
                      "operator": "within",
                      "value": "30d",
                      "filter": {
                          "match": "all",
                          "rules": [
                              { "field": "data.total", "operator": "between", "value": [10, 50] }
                          ]
                      }
                  }]
              }
          ]
      },
      "contact_count": null,
      "counted_at": null,
      "created_at": AT,
      "updated_at": AT
  })
}

fn segment_page() -> Value {
  let item = json!({
      "id": "seg_1",
      "name": "Beta",
      "alias": "beta",
      "description": null,
      "type": "static",
      "contact_count": 12,
      "counted_at": null,
      "created_at": AT,
      "updated_at": AT
  });

  json!({ "data": [item], "total": 1, "prev_cursor": null, "next_cursor": null })
}

fn segment_member_page() -> Value {
  let member = json!({
      "id": "con_1",
      "email": "ada@example.com",
      "first_name": null,
      "last_name": null,
      "status": "pending",
      "joined_at": AT
  });

  json!({ "data": [member], "prev_cursor": null, "next_cursor": null })
}

#[tokio::test]
async fn maps_segment_methods_to_routes() {
  let mock = start_mock(replies(vec![
    segment_page(),
    segment(),
    segment(),
    segment(),
    status_ok(),
    segment_member_page(),
    json!({ "added": 1 }),
    json!({ "removed": 1 }),
  ]))
  .await;

  let client = mock.client();
  let segments = client.segments();
  let contact_ids = SegmentMembers { contact_ids: vec!["con_1".into()] };
  let email_rule = inboxjot::SegmentRule {
    field: "email".into(),
    operator: inboxjot::SegmentOperator::IsSet,
    value: None,
    filter: None,
  };
  let params = inboxjot::ListSegments {
    kind: Some(inboxjot::SegmentType::Dynamic),
    sort: Some(inboxjot::SegmentSort::Contacts),
    ..Default::default()
  };
  let create = inboxjot::CreateSegment {
    name: "Active".into(),
    kind: inboxjot::SegmentType::Dynamic,
    alias: Some("active".into()),
    conditions: Some(inboxjot::SegmentConditions {
      matching: inboxjot::SegmentMatch::Any,
      rules: vec![
        SegmentCondition::Rule(email_rule.clone()),
        SegmentCondition::Group(inboxjot::SegmentConditions {
          matching: inboxjot::SegmentMatch::All,
          rules: vec![SegmentCondition::Rule(email_rule)],
        }),
      ],
    }),
    ..Default::default()
  };
  let update = inboxjot::UpdateSegment { description: Some(None), ..Default::default() };
  let members = inboxjot::ListSegmentMembers::default();

  segments.list(&params).await.unwrap();
  segments.create(&create).await.unwrap();
  segments.get("seg_1").await.unwrap();
  segments.update("seg_1", &update).await.unwrap();
  segments.delete("seg_1").await.unwrap();
  segments.list_members("seg_1", &members).await.unwrap();
  segments.add_members("seg_1", &contact_ids).await.unwrap();
  let removed = segments.remove_members("seg_1", &contact_ids).await.unwrap();

  assert_eq!(removed.removed, 1);
  assert_routes(
    &mock,
    &[
      ("GET", "/v1/segments?type=dynamic&sort=contacts"),
      ("POST", "/v1/segments"),
      ("GET", "/v1/segments/seg_1"),
      ("PATCH", "/v1/segments/seg_1"),
      ("DELETE", "/v1/segments/seg_1"),
      ("GET", "/v1/segments/seg_1/members"),
      ("POST", "/v1/segments/seg_1/members"),
      ("DELETE", "/v1/segments/seg_1/members"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
        "name": "Active",
        "type": "dynamic",
        "alias": "active",
        "conditions": {
            "match": "any",
            "rules": [
                { "field": "email", "operator": "is_set" },
                { "match": "all", "rules": [{ "field": "email", "operator": "is_set" }] }
            ]
        }
    })
  );
  assert_eq!(requests[3].json(), json!({ "description": null }));
  assert_eq!(requests[6].body, r#"{"contact_ids":["con_1"]}"#);
  assert_eq!(requests[7].body, r#"{"contact_ids":["con_1"]}"#);
  assert_eq!(requests[7].header("content-type"), Some("application/json"));
}

#[test]
fn decodes_segments() {
  let raw = segment();
  let segment: inboxjot::Segment = serde_json::from_value(raw.clone()).unwrap();
  assert_eq!(segment.kind, inboxjot::SegmentType::Dynamic);
  assert_eq!(segment.contact_count, None);
  assert_eq!(segment.alias.as_deref(), Some("active"));

  let conditions = segment.conditions.unwrap();
  assert_eq!(serde_json::to_value(&conditions).unwrap(), raw["conditions"]);
  assert_eq!(conditions.matching, inboxjot::SegmentMatch::All);
  let [
    SegmentCondition::Rule(email),
    SegmentCondition::Rule(opened),
    SegmentCondition::Group(plan),
  ] = conditions.rules.as_slice()
  else {
    panic!("two rules and a group: {:?}", conditions.rules);
  };
  assert_eq!(email.value, None);
  assert_eq!(opened.operator, inboxjot::SegmentOperator::AtLeast);
  assert_eq!(opened.value, Some(json!({ "count": 2, "days": 30 })));
  assert_eq!(plan.matching, inboxjot::SegmentMatch::Any);
  assert_eq!(plan.rules.len(), 1);

  let page: inboxjot::SegmentPage = serde_json::from_value(segment_page()).unwrap();
  assert_eq!(page.data[0].kind, inboxjot::SegmentType::Static);
  assert_eq!(page.data[0].contact_count, Some(12));
  assert_eq!(page.data[0].alias.as_deref(), Some("beta"));

  let members: inboxjot::SegmentMemberPage =
    serde_json::from_value(segment_member_page()).unwrap();
  assert_eq!(members.data[0].status, inboxjot::ContactStatus::Pending);
}

fn topic() -> Value {
  json!({
      "id": "top_1",
      "name": "Product updates",
      "alias": "product-updates",
      "description": null,
      "default_subscribed": true,
      "visibility": "public",
      "double_opt_in": false,
      "form_enabled": false,
      "sender_name": null,
      "sender_email": null,
      "redirect_url": null,
      "is_default": false,
      "counts": { "subscribed": 1, "pending": 0, "unsubscribed": 2 },
      "created_at": AT,
      "updated_at": AT
  })
}

fn topic_page() -> Value {
  json!({ "data": [topic()], "prev_cursor": null, "next_cursor": null })
}

#[tokio::test]
async fn maps_topic_methods_to_routes() {
  let mock =
    start_mock(replies(vec![topic_page(), topic(), topic(), topic(), status_ok()])).await;

  let client = mock.client();
  let topics = client.topics();
  let params = inboxjot::PageParams::default();
  let create = inboxjot::CreateTopic {
    name: "News".into(),
    alias: Some("news".into()),
    visibility: Some(inboxjot::TopicVisibility::Private),
    brand_id: Some("brd_1".into()),
    ..Default::default()
  };
  let update = inboxjot::UpdateTopic {
    sender_name: Some(None),
    brand_id: Some("brd_1".into()),
    ..Default::default()
  };

  topics.list(&params).await.unwrap();
  topics.create(&create).await.unwrap();
  topics.get("top_1").await.unwrap();
  topics.update("top_1", &update).await.unwrap();
  topics.delete("top_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/topics"),
      ("POST", "/v1/topics"),
      ("GET", "/v1/topics/top_1"),
      ("PATCH", "/v1/topics/top_1"),
      ("DELETE", "/v1/topics/top_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
      "name": "News",
      "alias": "news",
      "visibility": "private",
      "brand_id": "brd_1"
    })
  );
  assert_eq!(requests[3].json(), json!({ "sender_name": null, "brand_id": "brd_1" }));
}

#[test]
fn decodes_topics() {
  let page: inboxjot::TopicPage = serde_json::from_value(topic_page()).unwrap();
  let topic = &page.data[0];

  assert_eq!(topic.visibility, inboxjot::TopicVisibility::Public);
  assert_eq!(topic.sender_email, None);
  assert_eq!(topic.alias.as_deref(), Some("product-updates"));
  assert_eq!(topic.counts.unsubscribed, 2);
}

fn brand() -> Value {
  json!({
      "id": "brd_1",
      "name": "Pine",
      "slug": "pine",
      "logo_url": null,
      "is_default": false,
      "default_topic_id": null,
      "topic_count": 2,
      "created_at": AT,
      "updated_at": AT
  })
}

fn brand_page() -> Value {
  json!({ "data": [brand()], "prev_cursor": null, "next_cursor": null })
}

#[tokio::test]
async fn maps_brand_methods_to_routes() {
  let mock =
    start_mock(replies(vec![brand_page(), brand(), brand(), brand(), status_ok()])).await;

  let client = mock.client();
  let brands = client.brands().idempotency_key("brand-1");
  let params = inboxjot::PageParams::default();
  let input = inboxjot::BrandInput { name: "Pine".into() };

  brands.list(&params).await.unwrap();
  brands.create(&input).await.unwrap();
  brands.get("brd_1").await.unwrap();
  brands.update("brd_1", &input).await.unwrap();
  brands.delete("brd_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/brands"),
      ("POST", "/v1/brands"),
      ("GET", "/v1/brands/brd_1"),
      ("PATCH", "/v1/brands/brd_1"),
      ("DELETE", "/v1/brands/brd_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[1].json(), json!({ "name": "Pine" }));
  assert_eq!(requests[1].header("idempotency-key"), Some("brand-1"));
}

#[test]
fn decodes_brands() {
  let page: inboxjot::BrandPage = serde_json::from_value(brand_page()).unwrap();
  let brand = &page.data[0];

  assert_eq!(brand.slug, "pine");
  assert_eq!(brand.logo_url, None);
  assert_eq!(brand.topic_count, 2);
}

fn endpoint(extra: &Value) -> Value {
  let mut endpoint = json!({
      "id": "wh_1",
      "name": "Ops",
      "url": "https://acme.dev/hook",
      "events": ["email.bounced", "contact.deleted"],
      "status": "enabled",
      "disabled_reason": null,
      "created_at": AT,
      "updated_at": AT
  });

  for (key, value) in extra.as_object().unwrap() {
    endpoint[key] = value.clone();
  }

  endpoint
}

fn endpoint_page() -> Value {
  let item = endpoint(&json!({ "success_rate": null, "last_delivery_at": null }));
  json!({ "data": [item], "prev_cursor": null, "next_cursor": null })
}

fn endpoint_detail() -> Value {
  endpoint(&json!({
      "deliveries_24h": 3,
      "success_rate": 0.5,
      "avg_duration_ms": null,
      "retrying": 0,
      "recent_deliveries": [{
          "delivery_id": "dlv_1",
          "event_id": "evt_1",
          "event_type": "email.bounced",
          "endpoint_id": "wh_1",
          "email_id": "eml_1",
          "status": 500,
          "attempt": 2,
          "duration_ms": 120,
          "created_at": AT,
          "last_attempt_at": AT,
          "next_attempt_at": null
      }]
  }))
}

#[tokio::test]
async fn maps_webhook_methods_to_routes() {
  let mock = start_mock(replies(vec![
    endpoint_page(),
    endpoint(&json!({ "secret": "whsec_abc" })),
    endpoint_detail(),
    endpoint(&json!({})),
    status_ok(),
    json!({ "secret": "whsec_abc" }),
    json!({ "secret": "whsec_new" }),
    json!({ "delivery_id": "whd_1" }),
  ]))
  .await;

  let client = mock.client();
  let webhooks = client.webhooks().idempotency_key("k1");
  let params = inboxjot::PageParams::default();
  let create = inboxjot::CreateWebhookEndpoint {
    name: "Ops".into(),
    url: "https://acme.dev/hook".into(),
    events: vec![inboxjot::WebhookEventType::EmailBounced],
  };
  let update = inboxjot::UpdateWebhookEndpoint {
    status: Some(inboxjot::EndpointStatus::Disabled),
    ..Default::default()
  };

  webhooks.list(&params).await.unwrap();
  let created = webhooks.create(&create).await.unwrap();
  webhooks.get("wh_1").await.unwrap();
  webhooks.update("wh_1", &update).await.unwrap();
  webhooks.delete("wh_1").await.unwrap();
  let secret = webhooks.get_secret("wh_1").await.unwrap();
  assert_eq!(secret.secret, "whsec_abc");
  let rotated = webhooks.rotate_secret("wh_1").await.unwrap();
  assert_eq!(rotated.secret, "whsec_new");
  let queued = webhooks.send_test("wh_1").await.unwrap();
  assert_eq!(queued.delivery_id, "whd_1");

  assert_eq!(created.secret, "whsec_abc");
  assert_routes(
    &mock,
    &[
      ("GET", "/v1/webhooks"),
      ("POST", "/v1/webhooks"),
      ("GET", "/v1/webhooks/wh_1"),
      ("PATCH", "/v1/webhooks/wh_1"),
      ("DELETE", "/v1/webhooks/wh_1"),
      ("GET", "/v1/webhooks/wh_1/secret"),
      ("POST", "/v1/webhooks/wh_1/secret"),
      ("POST", "/v1/webhooks/wh_1/test"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
        "name": "Ops",
        "url": "https://acme.dev/hook",
        "events": ["email.bounced"]
    })
  );
  assert_eq!(requests[1].header("idempotency-key"), None);
  assert_eq!(requests[3].json(), json!({ "status": "disabled" }));
  assert_eq!(requests[5].header("idempotency-key"), None);
  assert_eq!(requests[6].header("idempotency-key"), None);
  assert_eq!(requests[6].body, "");
  assert_eq!(requests[7].header("idempotency-key"), Some("k1"));
  assert_eq!(requests[7].body, "");
}

#[test]
fn decodes_webhooks() {
  let page: inboxjot::WebhookEndpointPage =
    serde_json::from_value(endpoint_page()).unwrap();
  assert_eq!(page.data[0].events[1], inboxjot::WebhookEventType::ContactDeleted);
  assert_eq!(page.data[0].success_rate, None);

  let detail: inboxjot::WebhookEndpointDetail =
    serde_json::from_value(endpoint_detail()).unwrap();
  assert_eq!(detail.success_rate, Some(0.5));
  assert_eq!(detail.avg_duration_ms, None);
  assert_eq!(detail.recent_deliveries[0].next_attempt_at, None);

  let new_event = endpoint(&json!({ "events": ["domain.deleted"], "status": "paused" }));
  let endpoint: inboxjot::WebhookEndpoint = serde_json::from_value(new_event).unwrap();
  assert_eq!(endpoint.events[0], inboxjot::WebhookEventType::Unknown);
  assert_eq!(endpoint.status, inboxjot::EndpointStatus::Unknown);
}

fn webhook_delivery_page() -> Value {
  let item = json!({
      "delivery_id": "whd_1",
      "event_id": "evt_1",
      "event_type": "email.delivered",
      "endpoint_id": "wh_1",
      "email_id": "eml_1",
      "status": 200,
      "attempt": 1,
      "duration_ms": 81,
      "created_at": AT,
      "last_attempt_at": AT,
      "next_attempt_at": null,
      "endpoint_name": "Ops"
  });

  json!({ "next_cursor": "c2", "prev_cursor": null, "data": [item] })
}

fn webhook_delivery_detail() -> Value {
  json!({
      "delivery_id": "whd_1",
      "event_id": "evt_1",
      "event_type": "email.delivered",
      "email_id": "eml_1",
      "endpoint_id": "wh_1",
      "endpoint_name": null,
      "endpoint_url": null,
      "payload": "{\"id\":\"evt_1\"}",
      "created_at": AT,
      "next_attempt_at": null,
      "headers": {
          "Content-Type": "application/json",
          "User-Agent": "Inboxjot-Webhooks/1.0",
          "webhook-id": "evt_1",
          "webhook-timestamp": "1792582928",
          "webhook-signature": "v1,K5oZfzN95Z9UVu1EsfQmfVNQhnkZ2pj9o9NDN/H/pI4="
      },
      "attempts": [
          {
              "attempt": 1,
              "status": 503,
              "duration_ms": 410,
              "error": "Service Unavailable",
              "response_body": "unavailable",
              "attempted_at": AT
          },
          {
              "attempt": 2,
              "status": 200,
              "duration_ms": 81,
              "error": "",
              "response_body": "ok",
              "attempted_at": AT
          }
      ]
  })
}

#[tokio::test]
async fn maps_webhook_delivery_methods_to_routes() {
  let mock = start_mock(replies(vec![
    webhook_delivery_page(),
    webhook_delivery_detail(),
    json!({ "delivery_id": "whd_2" }),
  ]))
  .await;

  let client = mock.client();
  let params = inboxjot::ListWebhookDeliveries {
    endpoint_id: Some("wh_1".into()),
    event_type: Some("email.delivered,email.bounced".into()),
    outcome: Some("failed".into()),
    query: Some("evt_1".into()),
    direction: Some(inboxjot::SortDirection::Asc),
    after: Some("c1".into()),
    before: Some("c0".into()),
    per_page: Some(10),
  };

  let page = client.webhook_deliveries().list(&params).await.unwrap();
  assert_eq!(page.data[0].endpoint_name.as_deref(), Some("Ops"));
  let detail = client.webhook_deliveries().get("whd_1").await.unwrap();
  assert_eq!(detail.attempts.len(), 2);
  let replayed = client
    .webhook_deliveries()
    .idempotency_key("replay-1")
    .replay("whd_1")
    .await
    .unwrap();
  assert_eq!(replayed.delivery_id, "whd_2");

  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/webhook-deliveries?endpoint_id=wh_1&event_type=email.delivered%2Cemail.bounced&outcome=failed&query=evt_1&direction=asc&after=c1&before=c0&per_page=10",
      ),
      ("GET", "/v1/webhook-deliveries/whd_1"),
      ("POST", "/v1/webhook-deliveries/whd_1/replay"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[2].body, "");
  assert_eq!(requests[2].header("idempotency-key"), Some("replay-1"));
}

#[test]
fn decodes_webhook_deliveries() {
  let page: inboxjot::WebhookDeliveryPage =
    serde_json::from_value(webhook_delivery_page()).unwrap();
  assert_eq!(page.data[0].status, 200);
  assert_eq!(page.data[0].next_attempt_at, None);
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));
  assert_eq!(page.prev_cursor, None);

  let detail: inboxjot::WebhookDeliveryDetail =
    serde_json::from_value(webhook_delivery_detail()).unwrap();
  assert_eq!(detail.endpoint_name, None);
  assert_eq!(detail.endpoint_url, None);
  assert_eq!(detail.payload, r#"{"id":"evt_1"}"#);
  assert_eq!(detail.headers.content_type, "application/json");
  assert_eq!(detail.headers.user_agent, "Inboxjot-Webhooks/1.0");
  assert_eq!(detail.headers.webhook_id, "evt_1");
  assert_eq!(detail.headers.webhook_timestamp, "1792582928");
  assert!(detail.headers.webhook_signature.starts_with("v1,"));
  assert_eq!(detail.attempts[0].status, 503);
  assert_eq!(detail.attempts[0].error, "Service Unavailable");
  assert_eq!(detail.attempts[1].response_body, "ok");
}

fn api_key_page() -> Value {
  let item = json!({
      "id": "api_1",
      "name": "Production",
      "created_at": AT,
      "last_used_at": null,
      "status": "active",
      "permission": "custom",
      "scopes": ["emails:write", "contacts:read"],
      "domain_id": null,
      "domain_name": null,
      "expires_at": null
  });

  json!({ "data": [item], "prev_cursor": null, "next_cursor": "c2", "total": 3 })
}

fn api_key_detail() -> Value {
  json!({
      "id": "api_1",
      "name": "Production",
      "created_at": AT,
      "last_used_at": AT,
      "status": "inactive",
      "permission": "tracking",
      "scopes": [],
      "domain_id": "dom_1",
      "ip_allowlist": ["203.0.113.10"],
      "allowed_events": ["signed_up"],
      "expires_at": null,
      "creator_name": null,
      "previous_expires_at": AT,
      "domain_name": "acme.dev",
      "sent_last_30_days": 1204,
      "delivered_last_30_days": 1196,
      "bounced_last_30_days": 3,
      "requests_last_30_days": 5_000_000_000_u64,
      "errors_last_30_days": 4,
      "requests_per_second": 10,
      "recent_emails": [{
          "id": "eml_1",
          "to": ["ada@example.com"],
          "subject": "Your receipt",
          "status": "delivered",
          "created_at": AT
      }],
      "recent_requests": [{
          "request_id": "req_1",
          "method": "POST",
          "path": "/v1/emails",
          "status": 200,
          "duration_ms": 48,
          "ip_address": "203.0.113.10",
          "occurred_at": AT
      }]
  })
}

fn created_api_key() -> Value {
  json!({
      "id": "api_1",
      "workspace_id": "ws_1",
      "creator_id": "usr_1",
      "name": "Browser",
      "token": "ibx_Q2pX7aN4_MfKQ9r1GKG3tZ8vQ2pX7aN4b",
      "status": "active",
      "permission": "tracking",
      "scopes": [],
      "domain_id": null,
      "ip_allowlist": [],
      "allowed_events": ["signed_up"],
      "signing_secret": "sig_abc",
      "expires_at": AT,
      "previous_expires_at": null,
      "last_used_at": null,
      "created_at": AT,
      "updated_at": AT
  })
}

fn rolled_api_key() -> Value {
  json!({
      "id": "api_1",
      "name": "Browser",
      "previous_expires_at": AT,
      "token": "ibx_Hk3Lm9Qz_Vb7Rt2Wq5Xn8Ys1Za4Pc6Md0",
      "signing_secret": null
  })
}

#[tokio::test]
async fn maps_api_key_methods_to_routes() {
  let mock = start_mock(replies(vec![
    api_key_page(),
    api_key_detail(),
    created_api_key(),
    rolled_api_key(),
    status_ok(),
  ]))
  .await;

  let client = mock.client();
  let api_keys = client.api_keys().idempotency_key("k1");
  let create = inboxjot::CreateApiKey {
    name: "CI".into(),
    permission: Some(inboxjot::ApiKeyPermission::Custom),
    scopes: Some(vec![inboxjot::ApiKeyScope::EmailsWrite]),
    expires_in: Some("90d".into()),
    ..Default::default()
  };
  let roll = inboxjot::RollApiKey { old_key_expires_in: Some("1h".into()) };
  let params = inboxjot::ListApiKeys {
    query: Some("prod".into()),
    after: Some("c1".into()),
    before: Some("c0".into()),
    per_page: Some(10),
  };

  let page = client.api_keys().list(&params).await.unwrap();
  assert_eq!(page.total, 3);
  let detail = client.api_keys().get("api_1").await.unwrap();
  assert_eq!(detail.recent_emails[0].id, "eml_1");
  api_keys.create(&create).await.unwrap();
  api_keys.roll("api_1", &roll).await.unwrap();
  api_keys.delete("api_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/api-keys?query=prod&after=c1&before=c0&per_page=10"),
      ("GET", "/v1/api-keys/api_1"),
      ("POST", "/v1/api-keys"),
      ("POST", "/v1/api-keys/api_1/roll"),
      ("DELETE", "/v1/api-keys/api_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[2].json(),
    json!({
        "name": "CI",
        "permission": "custom",
        "scopes": ["emails:write"],
        "expires_in": "90d"
    })
  );
  assert_eq!(requests[2].header("idempotency-key"), None);
  assert_eq!(requests[3].json(), json!({ "old_key_expires_in": "1h" }));
  assert_eq!(requests[3].header("idempotency-key"), None);
  assert_eq!(requests[4].header("idempotency-key"), Some("k1"));
  assert_eq!(requests[4].body, "");
}

#[test]
fn decodes_api_keys() {
  let page: inboxjot::ApiKeyPage = serde_json::from_value(api_key_page()).unwrap();
  let item = &page.data[0];
  assert_eq!(item.status, inboxjot::ApiKeyStatus::Active);
  assert_eq!(item.permission, inboxjot::ApiKeyPermission::Custom);
  assert_eq!(
    item.scopes,
    [inboxjot::ApiKeyScope::EmailsWrite, inboxjot::ApiKeyScope::ContactsRead]
  );
  assert_eq!(item.domain_name, None);
  assert_eq!(item.last_used_at, None);
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));

  let detail: inboxjot::ApiKeyDetail = serde_json::from_value(api_key_detail()).unwrap();
  assert_eq!(detail.status, inboxjot::ApiKeyStatus::Inactive);
  assert_eq!(detail.permission, inboxjot::ApiKeyPermission::Tracking);
  assert_eq!(detail.ip_allowlist, ["203.0.113.10"]);
  assert_eq!(detail.allowed_events, ["signed_up"]);
  assert_eq!(detail.creator_name, None);
  assert_eq!(detail.domain_name.as_deref(), Some("acme.dev"));
  assert_eq!(detail.requests_last_30_days, 5_000_000_000);
  assert_eq!(detail.requests_per_second, 10);
  assert_eq!(detail.recent_emails[0].status, inboxjot::EmailStatus::Delivered);
  assert_eq!(detail.recent_requests[0].duration_ms, 48);

  let created: inboxjot::CreatedApiKey =
    serde_json::from_value(created_api_key()).unwrap();
  assert_eq!(created.token, "ibx_Q2pX7aN4_MfKQ9r1GKG3tZ8vQ2pX7aN4b");
  assert_eq!(created.signing_secret.as_deref(), Some("sig_abc"));
  assert_eq!(created.permission, inboxjot::ApiKeyPermission::Tracking);
  assert_eq!(created.allowed_events, ["signed_up"]);

  let rolled: inboxjot::RolledApiKey = serde_json::from_value(rolled_api_key()).unwrap();
  assert_eq!(rolled.token, "ibx_Hk3Lm9Qz_Vb7Rt2Wq5Xn8Ys1Za4Pc6Md0");
  assert_eq!(rolled.signing_secret, None);
  assert_eq!(rolled.previous_expires_at.as_deref(), Some(AT));

  let mut new_values = api_key_page();
  new_values["data"][0]["status"] = json!("revoked");
  new_values["data"][0]["permission"] = json!("billing");
  new_values["data"][0]["scopes"] = json!(["billing:read"]);
  let page: inboxjot::ApiKeyPage = serde_json::from_value(new_values).unwrap();
  assert_eq!(page.data[0].status, inboxjot::ApiKeyStatus::Unknown);
  assert_eq!(page.data[0].permission, inboxjot::ApiKeyPermission::Unknown);
  assert_eq!(page.data[0].scopes, [inboxjot::ApiKeyScope::Unknown]);
}

fn contact_import() -> Value {
  json!({
      "id": "imp_1",
      "workspace_id": "ws_1",
      "file_name": "contacts.csv",
      "file_key": "imports/ws_1/1.csv",
      "mapping": { "Email": "email", "First name": "first_name", "Notes": null },
      "status": "completed",
      "total_rows": 3,
      "processed_rows": 3,
      "created_count": 2,
      "updated_count": 0,
      "skipped_count": 1,
      "errors": [{ "row": 3, "email": "", "reason": "Not a valid email address" }],
      "creator_id": "usr_1",
      "completed_at": AT,
      "created_at": AT,
      "updated_at": AT,
      "segment_id": null,
      "topic_id": "top_1"
  })
}

#[tokio::test]
async fn maps_contact_import_methods_to_routes() {
  let target =
    json!({ "upload_url": "https://r2.example/put?sig=1", "key": "imports/1" });
  let mock = start_mock(vec![
    reply(200, json!([contact_import()])),
    reply(200, target),
    reply(201, contact_import()),
    reply(200, contact_import()),
  ])
  .await;

  let client = mock.client();
  let upload =
    inboxjot::CreateImportUploadUrl { content_type: "text/csv".into(), size: 2_048 };
  let mapping =
    [("Email".to_owned(), Some("email".to_owned())), ("Notes".to_owned(), None)];
  let import = inboxjot::CreateContactImport {
    file_key: "imports/1".into(),
    file_name: "contacts.csv".into(),
    total_rows: 3,
    mapping: mapping.into(),
    segment_id: Some("customers".into()),
    topic_id: Some("top_1".into()),
    topic_consent: Some(true),
  };

  let imports = client.contact_imports().list().await.unwrap();
  assert_eq!(imports[0].id, "imp_1");
  let target = client
    .contact_imports()
    .idempotency_key("k1")
    .create_upload_url(&upload)
    .await
    .unwrap();
  assert_eq!(target.upload_url, "https://r2.example/put?sig=1");
  assert_eq!(target.key, "imports/1");
  let created = client
    .contact_imports()
    .idempotency_key("k2")
    .create(&import)
    .await
    .unwrap();
  assert_eq!(created.topic_id.as_deref(), Some("top_1"));
  client.contact_imports().get("imp_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/contact-imports"),
      ("POST", "/v1/contact-imports/presign"),
      ("POST", "/v1/contact-imports"),
      ("GET", "/v1/contact-imports/imp_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[1].json(), json!({ "content_type": "text/csv", "size": 2_048 }));
  assert_eq!(requests[1].header("idempotency-key"), Some("k1"));
  assert_eq!(
    requests[2].json(),
    json!({
        "file_key": "imports/1",
        "file_name": "contacts.csv",
        "total_rows": 3,
        "mapping": { "Email": "email", "Notes": null },
        "segment_id": "customers",
        "topic_id": "top_1",
        "topic_consent": true
    })
  );
  assert_eq!(requests[2].header("idempotency-key"), Some("k2"));

  let plain = inboxjot::CreateContactImport {
    file_key: "imports/2".into(),
    file_name: "more.csv".into(),
    total_rows: 1,
    ..Default::default()
  };
  assert_eq!(
    serde_json::to_value(&plain).unwrap(),
    json!({
        "file_key": "imports/2",
        "file_name": "more.csv",
        "total_rows": 1,
        "mapping": {}
    })
  );
}

#[test]
fn decodes_contact_imports() {
  let import: inboxjot::ContactImport = serde_json::from_value(contact_import()).unwrap();
  assert_eq!(import.status, "completed");
  assert_eq!(import.file_key.as_deref(), Some("imports/ws_1/1.csv"));
  assert_eq!(import.mapping["Email"].as_deref(), Some("email"));
  assert_eq!(import.mapping["Notes"], None);
  assert_eq!(import.skipped_count, 1);
  assert_eq!(import.errors[0].row, 3);
  assert_eq!(import.errors[0].reason, "Not a valid email address");
  assert_eq!(import.segment_id, None);
  assert_eq!(import.completed_at.as_deref(), Some(AT));

  let mut queued = contact_import();
  queued["file_key"] = json!(null);
  queued["completed_at"] = json!(null);
  let import: inboxjot::ContactImport = serde_json::from_value(queued).unwrap();
  assert_eq!(import.file_key, None);
  assert_eq!(import.completed_at, None);
}

fn contact_properties() -> Value {
  json!([
      {
          "id": "cpr_1",
          "workspace_id": "ws_1",
          "key": "plan",
          "label": "Plan",
          "type": "choice",
          "options": ["free", "pro"],
          "created_at": AT,
          "updated_at": AT
      },
      {
          "id": "cpr_2",
          "workspace_id": "ws_1",
          "key": "seats",
          "label": "Seats",
          "type": "number",
          "options": null,
          "created_at": AT,
          "updated_at": AT
      },
      {
          "id": "cpr_3",
          "workspace_id": "ws_1",
          "key": "home",
          "label": "Home",
          "type": "location",
          "options": null,
          "created_at": AT,
          "updated_at": AT
      }
  ])
}

#[tokio::test]
async fn lists_contact_properties() {
  let mock = start_mock(replies(vec![contact_properties()])).await;

  let properties = mock.client().contact_properties().list().await.unwrap();
  assert_eq!(properties.len(), 3);
  assert_eq!(properties[0].key, "plan");
  assert_eq!(properties[0].kind, inboxjot::ContactPropertyType::Choice);
  assert_eq!(
    properties[0].options.as_deref(),
    Some(&["free".to_owned(), "pro".to_owned()][..])
  );
  assert_eq!(properties[1].kind, inboxjot::ContactPropertyType::Number);
  assert_eq!(properties[1].options, None);
  assert_eq!(properties[2].kind, inboxjot::ContactPropertyType::Unknown);

  assert_routes(&mock, &[("GET", "/v1/contact-properties")]);
}

fn export() -> Value {
  json!({
      "id": "exp_1",
      "kind": "contacts",
      "status": "queued",
      "file_name": "contacts-acme-2026-10-14.csv",
      "row_count": 0,
      "error": null,
      "created_at": AT,
      "completed_at": null,
      "download_url": null
  })
}

#[tokio::test]
async fn maps_export_methods_to_routes() {
  let mock = start_mock(vec![
    reply(200, json!([export()])),
    reply(201, export()),
    reply(200, export()),
  ])
  .await;

  let client = mock.client();
  let contacts = inboxjot::CreateExport::Contacts(inboxjot::ContactExportFilters {
    status: Some(inboxjot::ContactStatus::Subscribed),
    segment_id: Some("seg_1".into()),
    query: None,
  });

  let exports = client.exports().list().await.unwrap();
  assert_eq!(exports[0].id, "exp_1");
  let created = client
    .exports()
    .idempotency_key("k1")
    .create(&contacts)
    .await
    .unwrap();
  assert_eq!(created.status, "queued");
  client.exports().get("exp_1").await.unwrap();

  assert_routes(
    &mock,
    &[("GET", "/v1/exports"), ("POST", "/v1/exports"), ("GET", "/v1/exports/exp_1")],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
        "kind": "contacts",
        "filters": { "status": "subscribed", "segment_id": "seg_1" }
    })
  );
  assert_eq!(requests[1].header("idempotency-key"), Some("k1"));
}

#[test]
fn builds_each_kind_of_export() {
  use inboxjot::CreateExport;

  let exports = [
    (CreateExport::Contacts(inboxjot::ContactExportFilters::default()), "contacts"),
    (CreateExport::Emails(inboxjot::EmailExportFilters::default()), "emails"),
    (
      CreateExport::Suppressions(inboxjot::SuppressionExportFilters::default()),
      "suppressions",
    ),
    (CreateExport::Logs(inboxjot::LogExportFilters::default()), "logs"),
    (CreateExport::AuditEvents(inboxjot::AuditExportFilters::default()), "audit_events"),
    (
      CreateExport::WebhookDeliveries(inboxjot::WebhookDeliveryExportFilters::default()),
      "webhook_deliveries",
    ),
    (CreateExport::Analytics(inboxjot::AnalyticsExportFilters::default()), "analytics"),
    (CreateExport::Messages(inboxjot::MessageExportFilters::default()), "messages"),
  ];
  for (export, kind) in exports {
    assert_eq!(
      serde_json::to_value(&export).unwrap(),
      json!({ "kind": kind, "filters": {} })
    );
  }

  let analytics = CreateExport::Analytics(inboxjot::AnalyticsExportFilters {
    from: Some("2026-10-01".into()),
    to: Some("2026-10-31".into()),
    timezone: Some("Europe/Berlin".into()),
    domain_ids: Some(vec!["dom_1".into()]),
    email_kind: Some("campaign".into()),
    email_source: Some("campaign".into()),
  });
  assert_eq!(
    serde_json::to_value(&analytics).unwrap(),
    json!({
        "kind": "analytics",
        "filters": {
            "from": "2026-10-01",
            "to": "2026-10-31",
            "timezone": "Europe/Berlin",
            "domain_ids": ["dom_1"],
            "email_kind": "campaign",
            "email_source": "campaign"
        }
    })
  );

  let messages = CreateExport::Messages(inboxjot::MessageExportFilters {
    search: Some("refund".into()),
    ..Default::default()
  });
  assert_eq!(
    serde_json::to_value(&messages).unwrap(),
    json!({ "kind": "messages", "filters": { "search": "refund" } })
  );
}

#[test]
fn decodes_exports() {
  let queued: inboxjot::Export = serde_json::from_value(export()).unwrap();
  assert_eq!(queued.kind, "contacts");
  assert_eq!(queued.row_count, 0);
  assert_eq!(queued.error, None);
  assert_eq!(queued.completed_at, None);
  assert_eq!(queued.download_url, None);

  let mut completed = export();
  completed["status"] = json!("completed");
  completed["row_count"] = json!(3230);
  completed["completed_at"] = json!(AT);
  completed["download_url"] = json!("https://files.example/exp_1?sig=1");
  let completed: inboxjot::Export = serde_json::from_value(completed).unwrap();
  assert_eq!(completed.status, "completed");
  assert_eq!(completed.row_count, 3230);
  assert_eq!(completed.completed_at.as_deref(), Some(AT));
  assert_eq!(
    completed.download_url.as_deref(),
    Some("https://files.example/exp_1?sig=1")
  );

  let mut failed = export();
  failed["status"] = json!("failed");
  failed["error"] = json!("The export took too long");
  let failed: inboxjot::Export = serde_json::from_value(failed).unwrap();
  assert_eq!(failed.error.as_deref(), Some("The export took too long"));
}

fn log_page() -> Value {
  let item = json!({
      "request_id": "req_1",
      "method": "POST",
      "path": "/v1/emails",
      "status": 422,
      "summary": "",
      "api_key_id": "api_1",
      "occurred_at": AT,
      "duration_ms": 12,
      "error_name": "validation_error",
      "error_message": "The to field is required",
      "api_key_name": "Production",
      "caller_kind": "key"
  });

  json!({ "next_cursor": "req_0", "prev_cursor": null, "data": [item] })
}

fn log_detail() -> Value {
  json!({
      "request_id": "req_1",
      "method": "POST",
      "path": "/v1/emails",
      "status": 200,
      "summary": "Queued an email to ada@example.com",
      "api_key_id": "api_1",
      "occurred_at": AT,
      "duration_ms": 84,
      "resource_id": "eml_1",
      "request_body": "{\"to\":\"ada@example.com\"}",
      "response_body": "{\"id\":\"eml_1\"}",
      "response_size": 14,
      "ip_address": "203.0.113.7",
      "api_key_name": null,
      "caller_kind": null
  })
}

#[tokio::test]
async fn maps_log_methods_to_routes() {
  let mock = start_mock(replies(vec![log_page(), log_detail()])).await;

  let client = mock.client();
  let params = inboxjot::ListLogs {
    outcome: Some(inboxjot::LogOutcome::Failed),
    api_key_id: Some("api_1".into()),
    query: Some("emails".into()),
    direction: Some(inboxjot::SortDirection::Asc),
    after: Some("c1".into()),
    before: Some("c0".into()),
    per_page: Some(10),
  };

  let page = client.logs().list(&params).await.unwrap();
  assert_eq!(page.data[0].error_name, "validation_error");
  let detail = client.logs().get("req_1").await.unwrap();
  assert_eq!(detail.resource_id, "eml_1");

  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/logs?outcome=failed&api_key_id=api_1&query=emails&direction=asc&after=c1&before=c0&per_page=10",
      ),
      ("GET", "/v1/logs/req_1"),
    ],
  );
}

#[test]
fn decodes_logs() {
  let page: inboxjot::LogPage = serde_json::from_value(log_page()).unwrap();
  let log = &page.data[0];
  assert_eq!(log.status, 422);
  assert_eq!(log.summary, "");
  assert_eq!(log.duration_ms, 12);
  assert_eq!(log.error_message, "The to field is required");
  assert_eq!(log.api_key_name.as_deref(), Some("Production"));
  assert_eq!(log.caller_kind, Some(inboxjot::LogCallerKind::Key));
  assert_eq!(page.next_cursor.as_deref(), Some("req_0"));
  assert_eq!(page.prev_cursor, None);

  let detail: inboxjot::LogDetail = serde_json::from_value(log_detail()).unwrap();
  assert_eq!(detail.request_body, r#"{"to":"ada@example.com"}"#);
  assert_eq!(detail.response_body, r#"{"id":"eml_1"}"#);
  assert_eq!(detail.response_size, 14);
  assert_eq!(detail.ip_address, "203.0.113.7");
  assert_eq!(detail.api_key_name, None);
  assert_eq!(detail.caller_kind, None);

  let mut callers = log_page();
  callers["data"][0]["caller_kind"] = json!("app");
  let page: inboxjot::LogPage = serde_json::from_value(callers.clone()).unwrap();
  assert_eq!(page.data[0].caller_kind, Some(inboxjot::LogCallerKind::App));
  callers["data"][0]["caller_kind"] = json!("agent");
  let page: inboxjot::LogPage = serde_json::from_value(callers).unwrap();
  assert_eq!(page.data[0].caller_kind, Some(inboxjot::LogCallerKind::Unknown));
}

fn stat_totals(sent: u64) -> Value {
  json!({
      "sent": sent,
      "delivered": 118,
      "opened": 64,
      "clicked": 21,
      "bounced": 1,
      "soft_bounced": 2,
      "complained": 0,
      "unsubscribed": 3
  })
}

fn stats_report() -> Value {
  let mut day = stat_totals(120);
  day["day"] = json!("2026-10-14");

  json!({
      "from": "2026-10-14",
      "to": "2026-10-14",
      "tz": "Europe/Berlin",
      "stats": [day.clone()],
      "total": stat_totals(120),
      "previous": {
          "from": "2026-10-13",
          "to": "2026-10-13",
          "stats": [day],
          "total": stat_totals(90)
      },
      "domains": [{ "domain_id": "dom_1", "sent": 120 }],
      "links": [{ "url": "https://acme.dev/pricing", "clicks": 18 }],
      "sources": { "api": 70, "campaign": 50 },
      "refreshed_at": AT
  })
}

#[tokio::test]
async fn gets_stats_with_query_params() {
  let mock = start_mock(replies(vec![stats_report(), stats_report()])).await;

  let client = mock.client();
  let params = inboxjot::GetStats {
    from: "2026-10-14".into(),
    to: "2026-10-14".into(),
    tz: Some("Europe/Berlin".into()),
    domain_ids: Some("dom_1,dom_2".into()),
    kind: Some("campaign".into()),
    source: Some("campaign".into()),
    compare: Some(true),
  };
  let range = inboxjot::GetStats {
    from: "2026-10-01".into(),
    to: "2026-10-31".into(),
    ..Default::default()
  };

  let report = client.stats().get(&params).await.unwrap();
  assert_eq!(report.total.sent, 120);
  client.stats().get(&range).await.unwrap();

  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/stats?from=2026-10-14&to=2026-10-14&tz=Europe%2FBerlin&domain_ids=dom_1%2Cdom_2&kind=campaign&source=campaign&compare=true",
      ),
      ("GET", "/v1/stats?from=2026-10-01&to=2026-10-31"),
    ],
  );
}

#[test]
fn decodes_stats() {
  let report: inboxjot::StatsReport = serde_json::from_value(stats_report()).unwrap();
  assert_eq!(report.tz, "Europe/Berlin");
  assert_eq!(report.stats[0].day, "2026-10-14");
  assert_eq!(report.stats[0].totals.sent, 120);
  assert_eq!(report.total.delivered, 118);
  assert_eq!(report.total.opened, 64);
  assert_eq!(report.total.clicked, 21);
  assert_eq!(report.total.bounced, 1);
  assert_eq!(report.total.soft_bounced, 2);
  assert_eq!(report.total.complained, 0);
  assert_eq!(report.total.unsubscribed, 3);
  assert_eq!(report.domains[0].domain_id, "dom_1");
  assert_eq!(report.domains[0].sent, 120);
  assert_eq!(report.links[0].url, "https://acme.dev/pricing");
  assert_eq!(report.links[0].clicks, 18);
  assert_eq!(report.sources["api"], 70);
  assert_eq!(report.sources["campaign"], 50);
  assert_eq!(report.refreshed_at, AT);

  let previous = report.previous.unwrap();
  assert_eq!(previous.from, "2026-10-13");
  assert_eq!(previous.stats[0].totals.sent, 120);
  assert_eq!(previous.total.sent, 90);

  let mut alone = stats_report();
  alone["previous"] = json!(null);
  let report: inboxjot::StatsReport = serde_json::from_value(alone).unwrap();
  assert_eq!(report.previous, None);
}

fn suppression_page() -> Value {
  let bounce = json!({
      "id": "sup_1",
      "email": "ada@example.com",
      "reason": "bounce",
      "scope": "all",
      "expires_at": null,
      "details": "550 5.1.1 The mailbox does not exist",
      "source": "api",
      "creator_name": null,
      "source_email_id": "eml_1",
      "created_at": AT
  });
  let manual = json!({
      "id": "sup_2",
      "email": "grace@example.com",
      "reason": "manual",
      "scope": "marketing",
      "expires_at": AT,
      "details": null,
      "source": null,
      "creator_name": "Ada",
      "source_email_id": null,
      "created_at": AT
  });

  json!({ "data": [bounce, manual], "prev_cursor": null, "next_cursor": "c2" })
}

#[tokio::test]
async fn maps_suppression_methods_to_routes() {
  let mock = start_mock(replies(vec![
    suppression_page(),
    json!({ "added": 1, "skipped": 1 }),
    status_ok(),
  ]))
  .await;

  let client = mock.client();
  let params = inboxjot::ListSuppressions {
    reason: Some(inboxjot::SuppressionReason::Complaint),
    query: Some("example.com".into()),
    sort: Some("email".into()),
    direction: Some(inboxjot::SortDirection::Asc),
    after: Some("c1".into()),
    before: Some("c0".into()),
    per_page: Some(10),
  };
  let create = inboxjot::CreateSuppressions {
    emails: vec!["ada@example.com".into(), "grace@example.com".into()],
  };

  let page = client.suppressions().list(&params).await.unwrap();
  assert_eq!(page.data.len(), 2);
  let added = client
    .suppressions()
    .idempotency_key("k1")
    .create(&create)
    .await
    .unwrap();
  assert_eq!(added.added, 1);
  assert_eq!(added.skipped, 1);
  client
    .suppressions()
    .idempotency_key("k2")
    .delete("sup_1")
    .await
    .unwrap();

  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/suppressions?reason=complaint&query=example.com&sort=email&direction=asc&after=c1&before=c0&per_page=10",
      ),
      ("POST", "/v1/suppressions"),
      ("DELETE", "/v1/suppressions/sup_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({ "emails": ["ada@example.com", "grace@example.com"] })
  );
  assert_eq!(requests[1].header("idempotency-key"), Some("k1"));
  assert_eq!(requests[2].header("idempotency-key"), Some("k2"));
}

#[test]
fn decodes_suppressions() {
  let page: inboxjot::SuppressionPage =
    serde_json::from_value(suppression_page()).unwrap();
  let bounce = &page.data[0];
  assert_eq!(bounce.reason, inboxjot::SuppressionReason::Bounce);
  assert_eq!(bounce.scope, inboxjot::SuppressionScope::All);
  assert_eq!(bounce.source, Some(inboxjot::SuppressionSource::Api));
  assert_eq!(bounce.details.as_deref(), Some("550 5.1.1 The mailbox does not exist"));
  assert_eq!(bounce.source_email_id.as_deref(), Some("eml_1"));
  assert_eq!(bounce.expires_at, None);
  assert_eq!(bounce.creator_name, None);

  let manual = &page.data[1];
  assert_eq!(manual.reason, inboxjot::SuppressionReason::Manual);
  assert_eq!(manual.scope, inboxjot::SuppressionScope::Marketing);
  assert_eq!(manual.source, None);
  assert_eq!(manual.creator_name.as_deref(), Some("Ada"));
  assert_eq!(manual.expires_at.as_deref(), Some(AT));
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));

  let mut new_values = suppression_page();
  new_values["data"][0]["reason"] = json!("blocklist");
  new_values["data"][0]["scope"] = json!("transactional");
  new_values["data"][0]["source"] = json!("import");
  let page: inboxjot::SuppressionPage = serde_json::from_value(new_values).unwrap();
  assert_eq!(page.data[0].reason, inboxjot::SuppressionReason::Unknown);
  assert_eq!(page.data[0].scope, inboxjot::SuppressionScope::Unknown);
  assert_eq!(page.data[0].source, Some(inboxjot::SuppressionSource::Unknown));
}

#[test]
fn clears_an_alias_with_null() {
  let template = inboxjot::UpdateTemplate { alias: Some(None), ..Default::default() };
  let topic = inboxjot::UpdateTopic { alias: Some(None), ..Default::default() };
  let segment = inboxjot::UpdateSegment { alias: Some(None), ..Default::default() };

  let cleared = json!({ "alias": null });
  assert_eq!(serde_json::to_value(&template).unwrap(), cleared);
  assert_eq!(serde_json::to_value(&topic).unwrap(), cleared);
  assert_eq!(serde_json::to_value(&segment).unwrap(), cleared);
}

#[test]
fn sends_tracking_choices_only_when_set() {
  let email = SendEmail {
    to: vec!["ada@example.com".into()],
    open_tracking: Some(false),
    ..Default::default()
  };
  assert_eq!(
    serde_json::to_value(&email).unwrap(),
    json!({ "to": ["ada@example.com"], "open_tracking": false })
  );

  let batch = BatchEmail {
    to: vec!["ada@example.com".into()],
    click_tracking: Some(true),
    ..Default::default()
  };
  assert_eq!(
    serde_json::to_value(&batch).unwrap(),
    json!({ "to": ["ada@example.com"], "click_tracking": true })
  );
}

fn inbox() -> Value {
  json!({
      "id": "inb_1",
      "name": "Support",
      "local_part": "support",
      "domain_id": "dom_1",
      "address": "support@inbound.acme.dev",
      "host": "inbound.acme.dev",
      "destination": "forward",
      "webhook_endpoint": null,
      "forward_to": "team@acme.dev",
      "forward_status": "awaiting_approval",
      "forward_approver": { "id": "usr_1", "name": "Riti Shah" },
      "status": "pending",
      "paused_at": null,
      "paused_by": null,
      "stats": {
          "received": 182,
          "failed": 2,
          "held": 1,
          "last_message_at": AT,
          "received_last_day": 4,
          "delivered_last_day": 3,
          "spam_last_day": 1,
          "avg_delivery_ms": null
      },
      "created_at": AT,
      "updated_at": AT
  })
}

fn inbox_page() -> Value {
  json!({ "data": [inbox()], "total": 1, "prev_cursor": null, "next_cursor": "c2" })
}

fn inbound_totals() -> Value {
  json!({
      "received": 2,
      "delivered": 1,
      "webhook": 1,
      "api": 0,
      "forwarded": 0,
      "spam": 0,
      "virus": 0,
      "auth_failed": 0,
      "failed": 0,
      "rejected": 0,
      "active_inboxes": 1
  })
}

fn inbound_stats() -> Value {
  let mut day = inbound_totals();
  day["day"] = json!("2026-11-20");

  json!({
      "from": "2026-11-20",
      "to": "2026-11-20",
      "tz": "UTC",
      "stats": [day],
      "total": inbound_totals(),
      "previous": null,
      "refreshed_at": AT
  })
}

#[tokio::test]
async fn maps_inbox_methods_to_routes() {
  let mock = start_mock(vec![
    reply(200, inbox_page()),
    reply(201, inbox()),
    reply(200, inbox()),
    reply(200, inbox()),
    reply(200, status_ok()),
    reply(200, status_ok()),
    reply(200, inbox()),
    reply(200, inbound_stats()),
  ])
  .await;

  let client = mock.client();
  let inboxes = client.inboxes();
  let list = inboxjot::ListInboxes {
    search: Some("sup".into()),
    per_page: Some(10),
    ..Default::default()
  };
  let create = inboxjot::CreateInbox {
    forward_to: Some("team@acme.dev".into()),
    ..inboxjot::CreateInbox::new(
      "Support",
      "support",
      inboxjot::InboxDestination::Forward,
    )
  };
  let update = inboxjot::UpdateInbox {
    domain_id: Some(None),
    paused: Some(true),
    ..Default::default()
  };
  let stats = inboxjot::GetInboundStats {
    from: "2026-11-01".into(),
    to: "2026-11-30".into(),
    tz: Some("Asia/Dhaka".into()),
    ..Default::default()
  };

  inboxes.list(&list).await.unwrap();
  inboxes.create(&create).await.unwrap();
  inboxes.get("inb_1").await.unwrap();
  inboxes.update("inb_1", &update).await.unwrap();
  inboxes.delete("inb_1").await.unwrap();
  inboxes.send_test("inb_1").await.unwrap();
  inboxes.resend_forwarding_link("inb_1").await.unwrap();
  inboxes.stats(&stats).await.unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/inboxes?search=sup&per_page=10"),
      ("POST", "/v1/inboxes"),
      ("GET", "/v1/inboxes/inb_1"),
      ("PATCH", "/v1/inboxes/inb_1"),
      ("DELETE", "/v1/inboxes/inb_1"),
      ("POST", "/v1/inboxes/inb_1/test"),
      ("POST", "/v1/inboxes/inb_1/forwarding/resend"),
      ("GET", "/v1/inbound/stats?from=2026-11-01&to=2026-11-30&tz=Asia%2FDhaka"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({
        "name": "Support",
        "local_part": "support",
        "destination": "forward",
        "forward_to": "team@acme.dev"
    })
  );
  assert_eq!(requests[3].json(), json!({ "domain_id": null, "paused": true }));
}

#[test]
fn decodes_inboxes() {
  let page: inboxjot::InboxPage = serde_json::from_value(inbox_page()).unwrap();
  let inbox = &page.data[0];
  assert_eq!(inbox.destination, inboxjot::InboxDestination::Forward);
  assert_eq!(inbox.forward_status, Some(inboxjot::InboxForwardStatus::AwaitingApproval));
  assert_eq!(inbox.forward_approver.as_ref().map(|a| a.name.as_str()), Some("Riti Shah"));
  assert_eq!(inbox.status, inboxjot::InboxStatus::Pending);
  assert_eq!(inbox.stats.avg_delivery_ms, None);
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));

  let report: inboxjot::InboundStatsReport =
    serde_json::from_value(inbound_stats()).unwrap();
  assert_eq!(report.stats[0].day, "2026-11-20");
  assert_eq!(report.stats[0].totals.received, 2);
  assert_eq!(report.previous, None);
}

fn inbound_message() -> Value {
  json!({
      "id": "msg_1",
      "inbox_id": "inb_1",
      "inbox_name": "Support",
      "thread_id": "thr_1",
      "recipient": "support@inbound.acme.dev",
      "from": { "email": "riti@example.com", "name": "Riti Shah" },
      "subject": "Order 4821 arrived damaged",
      "preview": "Hi, the box was crushed.",
      "status": "held",
      "status_reason": "spam",
      "tags": ["billing"],
      "attachment_count": 1,
      "size": 48213,
      "received_at": AT
  })
}

fn inbound_message_detail() -> Value {
  let mut detail = inbound_message();
  let fields = json!({
      "to": ["support@inbound.acme.dev"],
      "cc": [],
      "reply_to": [],
      "message_id": "<CAF4mN2x7Qp@mail.example.com>",
      "in_reply_to": null,
      "references": [],
      "text": "Hi, the box was crushed.",
      "html": null,
      "reply_text": "Hi, the box was crushed.",
      "headers": [{ "name": "Subject", "value": "Order 4821 arrived damaged" }],
      "authentication": { "spf": "pass", "dkim": "fail", "dmarc": null },
      "spam": "fail",
      "virus": "pass",
      "attachments": [{
          "id": "att_1",
          "filename": "photo.jpg",
          "content_type": "image/jpeg",
          "size": 41820,
          "content_id": null,
          "disposition": "attachment",
          "blocked": false
      }],
      "deliveries": [{
          "endpoint_id": "whk_1",
          "endpoint_name": null,
          "url": null,
          "status": "retrying",
          "response_status": 500,
          "duration_ms": 182,
          "attempts": 2,
          "next_attempt_at": AT,
          "last_attempt_at": AT
      }],
      "previous_id": null,
      "next_id": "msg_0"
  });
  detail
    .as_object_mut()
    .unwrap()
    .extend(fields.as_object().unwrap().clone());

  detail
}

fn inbound_note() -> Value {
  json!({
      "id": "note_1",
      "body": "Refund approved.",
      "author": null,
      "api_key": { "id": "key_1", "name": "CI key" },
      "created_at": AT,
      "updated_at": AT
  })
}

fn inbound_timeline() -> Value {
  let event = json!({
      "kind": "message_written",
      "at": AT,
      "message_id": "msg_1",
      "email_id": null,
      "name": "Riti Shah",
      "address": "riti@example.com",
      "recipient": "support@inbound.acme.dev",
      "text": "Hi, the box was crushed.",
      "attachments": ["photo.jpg"],
      "status": "held",
      "source": null
  });

  json!({ "data": [event] })
}

#[tokio::test]
async fn maps_message_methods_to_routes() {
  let mock = start_mock(vec![
    reply(200, json!({ "data": [inbound_message()], "total": 1, "prev_cursor": null, "next_cursor": null })),
    reply(200, inbound_message_detail()),
    reply(200, inbound_message_detail()),
    reply(200, inbound_message_detail()),
    reply(200, inbound_message_detail()),
    reply(202, json!({ "id": "eml_1" })),
    reply(200, inbound_timeline()),
    reply(200, json!({ "data": ["billing"] })),
    reply(200, json!({ "data": [inbound_note()], "total": 1, "prev_cursor": null, "next_cursor": null })),
    reply(201, inbound_note()),
    reply(200, inbound_note()),
    reply(200, status_ok()),
  ])
  .await;

  let client = mock.client();
  let messages = client.messages();
  let list = inboxjot::ListMessages {
    status: Some("held,failed".into()),
    inbox_id: Some("inb_1".into()),
    tag: Some("billing".into()),
    direction: Some(inboxjot::SortDirection::Asc),
    ..Default::default()
  };
  let update = inboxjot::UpdateMessage {
    add_tags: vec!["billing".into()],
    ..Default::default()
  };
  let reply_body = inboxjot::ReplyMessage {
    from: "Acme <support@acme.dev>".into(),
    text: Some("A new mug is on its way.".into()),
    ..Default::default()
  };
  let tags = inboxjot::ListMessageTags { search: Some("bi".into()) };
  let note = inboxjot::InboundNoteInput { body: "Refund approved.".into() };
  let page = inboxjot::PageParams { per_page: Some(5), ..Default::default() };

  messages.list(&list).await.unwrap();
  messages.get("msg_1").await.unwrap();
  messages.update("msg_1", &update).await.unwrap();
  messages.release("msg_1").await.unwrap();
  messages.retry("msg_1").await.unwrap();
  let queued = messages.reply("msg_1", &reply_body).await.unwrap();
  messages.timeline("msg_1").await.unwrap();
  messages.tags(&tags).await.unwrap();
  messages.list_notes("msg_1", &page).await.unwrap();
  messages.create_note("msg_1", &note).await.unwrap();
  messages.update_note("msg_1", "note_1", &note).await.unwrap();
  messages.delete_note("msg_1", "note_1").await.unwrap();

  assert_eq!(queued.id, "eml_1");
  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/messages?status=held%2Cfailed&inbox_id=inb_1&tag=billing&direction=asc",
      ),
      ("GET", "/v1/messages/msg_1"),
      ("PATCH", "/v1/messages/msg_1"),
      ("POST", "/v1/messages/msg_1/release"),
      ("POST", "/v1/messages/msg_1/retry"),
      ("POST", "/v1/messages/msg_1/reply"),
      ("GET", "/v1/messages/msg_1/timeline"),
      ("GET", "/v1/messages/tags?search=bi"),
      ("GET", "/v1/messages/msg_1/notes?per_page=5"),
      ("POST", "/v1/messages/msg_1/notes"),
      ("PATCH", "/v1/messages/msg_1/notes/note_1"),
      ("DELETE", "/v1/messages/msg_1/notes/note_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[2].json(), json!({ "add_tags": ["billing"] }));
  assert_eq!(
    requests[5].json(),
    json!({ "from": "Acme <support@acme.dev>", "text": "A new mug is on its way." })
  );
  assert_eq!(requests[9].json(), json!({ "body": "Refund approved." }));
}

#[test]
fn decodes_inbound_messages() {
  let detail: inboxjot::InboundMessageDetail =
    serde_json::from_value(inbound_message_detail()).unwrap();
  assert_eq!(detail.message.status, inboxjot::InboundMessageStatus::Held);
  assert_eq!(detail.message.status_reason, Some(inboxjot::InboundStatusReason::Spam));
  assert_eq!(detail.message.from.name.as_deref(), Some("Riti Shah"));
  assert_eq!(detail.authentication.dkim, Some(inboxjot::InboundVerdict::Fail));
  assert_eq!(detail.authentication.dmarc, None);
  assert_eq!(detail.deliveries[0].status, inboxjot::InboundDeliveryStatus::Retrying);
  assert_eq!(detail.deliveries[0].response_status, Some(500));
  assert_eq!(detail.forward, None);

  let timeline: inboxjot::InboundThreadTimeline =
    serde_json::from_value(inbound_timeline()).unwrap();
  assert_eq!(timeline.data[0].kind, inboxjot::InboundThreadEventKind::MessageWritten);

  let note: inboxjot::InboundNote = serde_json::from_value(inbound_note()).unwrap();
  assert_eq!(note.author, None);
  assert_eq!(note.api_key.unwrap().name, "CI key");
}

fn inbound_thread() -> Value {
  json!({
      "id": "thr_1",
      "inbox_id": null,
      "subject": "Can I change my plan?",
      "message_count": 2,
      "last_message_at": AT,
      "created_at": AT
  })
}

fn inbound_thread_page() -> Value {
  json!({
      "data": [inbound_thread()],
      "total": 1,
      "prev_cursor": null,
      "next_cursor": "c2"
  })
}

fn inbound_thread_detail() -> Value {
  let mut thread = inbound_thread();
  thread["inbox_id"] = json!("inb_1");
  thread["messages"] = json!([
      {
          "kind": "received",
          "id": "msg_1",
          "from": { "email": "riti@example.com", "name": "Riti" },
          "to": ["support@inbound.acme.dev"],
          "subject": "Can I change my plan?",
          "text": "Hi! Can I move from yearly to monthly?",
          "status": "delivered",
          "at": AT
      },
      {
          "kind": "sent",
          "id": "eml_1",
          "from": { "email": "support@inbound.acme.dev", "name": null },
          "to": ["riti@example.com"],
          "subject": "Re: Can I change my plan?",
          "text": null,
          "status": "delivered",
          "at": AT
      }
  ]);
  thread
}

#[tokio::test]
async fn maps_thread_methods_to_routes() {
  let mock =
    start_mock(replies(vec![inbound_thread_page(), inbound_thread_detail()])).await;

  let client = mock.client();
  let threads = client.threads();
  let params = inboxjot::ListThreads {
    inbox_id: Some("inb_1".into()),
    per_page: Some(10),
    ..Default::default()
  };

  let page = threads.list(&params).await.unwrap();
  assert_eq!(page.total, 1);
  let detail = threads.get("thr_1").await.unwrap();
  assert_eq!(detail.messages.len(), 2);

  assert_routes(
    &mock,
    &[("GET", "/v1/threads?inbox_id=inb_1&per_page=10"), ("GET", "/v1/threads/thr_1")],
  );
}

#[test]
fn decodes_threads() {
  let page: inboxjot::InboundThreadPage =
    serde_json::from_value(inbound_thread_page()).unwrap();
  assert_eq!(page.data[0].inbox_id, None);
  assert_eq!(page.data[0].message_count, 2);
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));

  let detail: inboxjot::InboundThreadDetail =
    serde_json::from_value(inbound_thread_detail()).unwrap();
  assert_eq!(detail.thread.id, "thr_1");
  assert_eq!(detail.thread.inbox_id.as_deref(), Some("inb_1"));
  assert_eq!(detail.messages[0].kind, inboxjot::InboundThreadMessageKind::Received);
  assert_eq!(detail.messages[0].from.name.as_deref(), Some("Riti"));
  assert_eq!(detail.messages[1].kind, inboxjot::InboundThreadMessageKind::Sent);
  assert_eq!(detail.messages[1].text, None);

  let mut new_kind = inbound_thread_detail();
  new_kind["messages"][0]["kind"] = json!("draft");
  let detail: inboxjot::InboundThreadDetail = serde_json::from_value(new_kind).unwrap();
  assert_eq!(detail.messages[0].kind, inboxjot::InboundThreadMessageKind::Unknown);
}

fn automation_page() -> Value {
  let item = json!({
      "id": "aut_1",
      "name": "Welcome series",
      "description": null,
      "status": "on",
      "trigger": { "type": "event", "event": "user.created" },
      "entered_count": 120,
      "active_count": 14,
      "sent_count": 118,
      "turned_on_at": AT,
      "created_at": AT,
      "updated_at": AT,
      "trigger_label": "user.created"
  });

  json!({ "data": [item], "prev_cursor": null, "next_cursor": "cur_2" })
}

fn automation_conditions() -> Value {
  json!({
      "match": "all",
      "rules": [
          { "field": "data.plan", "operator": "is", "value": "pro" },
          {
              "match": "any",
              "rules": [
                  { "field": "email", "operator": "is_set" },
                  {
                      "field": "event.order.completed",
                      "operator": "at_least",
                      "value": { "count": 2, "days": 30 },
                      "filter": {
                          "match": "all",
                          "rules": [{
                              "field": "data.total",
                              "operator": "greater_than_or_equal",
                              "value": 49.5
                          }]
                      }
                  }
              ]
          }
      ]
  })
}

fn automation_steps() -> Value {
  json!({
      "s1": {
          "id": "s1",
          "type": "send_email",
          "template_id": "tpl_1",
          "from": "",
          "subject": "",
          "next": "s2"
      },
      "s2": {
          "id": "s2",
          "type": "wait",
          "amount": 2,
          "unit": "days",
          "window": {
              "days": ["mon", "fri"],
              "start": "09:00",
              "end": "17:00",
              "time_zone": "America/New_York"
          },
          "next": "s3"
      },
      "s3": {
          "id": "s3",
          "type": "wait_for_event",
          "paths": [{
              "name": null,
              "event": "order.completed",
              "conditions": null,
              "next": "s4"
          }],
          "timeout_amount": 3,
          "timeout_unit": "hours",
          "on_timeout": "branch",
          "timeout_next": null
      },
      "s4": {
          "id": "s4",
          "type": "check_if",
          "paths": [{ "name": "Pro", "conditions": automation_conditions(), "next": "s5" }],
          "no": null
      },
      "s5": {
          "id": "s5",
          "type": "random_split",
          "paths": [
              { "name": null, "percent": 30, "next": "s6" },
              { "percent": 70, "next": null }
          ]
      },
      "s6": {
          "id": "s6",
          "type": "update_contact",
          "field": "plan",
          "value": "{{event.plan}}",
          "next": "s7"
      },
      "s7": {
          "id": "s7",
          "type": "update_topic",
          "action": "subscribe",
          "topic_id": "top_1",
          "next": "s8"
      },
      "s8": {
          "id": "s8",
          "type": "update_segment",
          "action": "remove",
          "segment_id": null,
          "next": "s9"
      },
      "s9": {
          "id": "s9",
          "type": "track_event",
          "event": "trial.started",
          "data": { "plan": "{{event.plan}}" },
          "next": null
      }
  })
}

fn automation() -> Value {
  json!({
      "id": "aut_1",
      "workspace_id": "ws_1",
      "name": "Welcome series",
      "description": null,
      "status": "on",
      "trigger": {
          "type": "event",
          "event": "user.created",
          "conditions": automation_conditions()
      },
      "steps": automation_steps(),
      "first_step_id": "s1",
      "exit": {
          "events": [{ "event": "order.completed", "conditions": null }],
          "conditions": null
      },
      "allow_reentry": false,
      "entered_count": 120,
      "active_count": 14,
      "completed_count": 100,
      "exited_count": 6,
      "sent_count": 118,
      "creator_id": "usr_1",
      "turned_on_at": AT,
      "created_at": AT,
      "updated_at": AT,
      "trigger_label": "user.created",
      "templates": [{
          "id": "tpl_1",
          "name": "Welcome",
          "subject": "Welcome to Acme",
          "from": "Acme <hello@acme.com>",
          "preheader": "Here is how to start."
      }],
      "segments": [{ "id": "seg_1", "name": "Customers", "type": "static" }],
      "step_stats": {
          "s1": {
              "waiting": 0,
              "sent": 118,
              "opened": 74,
              "clicked": 21,
              "unsubscribed": 1,
              "yes": 0,
              "no": 0,
              "paths": []
          },
          "s5": {
              "waiting": 0,
              "sent": 0,
              "opened": 0,
              "clicked": 0,
              "unsubscribed": 0,
              "yes": 0,
              "no": 0,
              "paths": [30, 70]
          }
      },
      "problems": [{ "step_id": null, "message": "Add a trigger." }],
      "etag": "\"v1\""
  })
}

#[tokio::test]
async fn maps_automation_methods_to_routes() {
  let mock =
    start_mock(replies(vec![automation_page(), automation(), automation()])).await;

  let client = mock.client();
  let params = inboxjot::ListAutomations {
    query: Some("welcome".into()),
    status: Some("on,off".into()),
    sort: Some("entered".into()),
    direction: Some(inboxjot::SortDirection::Asc),
    ..Default::default()
  };
  let off = inboxjot::UpdateAutomationStatus { status: inboxjot::AutomationStatus::Off };

  let page = client.automations().list(&params).await.unwrap();
  assert_eq!(page.data[0].name, "Welcome series");
  let detail = client.automations().get("aut_1").await.unwrap();
  assert_eq!(detail.steps.len(), 9);
  client
    .automations()
    .idempotency_key("off-1")
    .update_status("aut_1", &off)
    .await
    .unwrap();

  assert_routes(
    &mock,
    &[
      ("GET", "/v1/automations?query=welcome&status=on%2Coff&sort=entered&direction=asc"),
      ("GET", "/v1/automations/aut_1"),
      ("POST", "/v1/automations/aut_1/status"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(requests[2].json(), json!({ "status": "off" }));
  assert_eq!(requests[2].header("idempotency-key"), Some("off-1"));
}

#[tokio::test]
async fn creates_updates_and_deletes_an_automation() {
  let deleted = json!({ "status": "ok" });
  let mock = start_mock(replies(vec![automation(), automation(), deleted])).await;
  let client = mock.client();
  let source: inboxjot::AutomationDetail = serde_json::from_value(automation()).unwrap();

  let create = inboxjot::CreateAutomation {
    name: "Welcome series".into(),
    trigger: source.trigger.clone(),
    steps: source.steps.clone(),
    first_step_id: Some("s1".into()),
    exit: source.exit.clone(),
    ..Default::default()
  };
  client
    .automations()
    .idempotency_key("k1")
    .create(&create)
    .await
    .unwrap();

  let update = inboxjot::UpdateAutomation {
    description: Some(None),
    steps: Some(source.steps.clone()),
    exit_waiting_contacts: Some(true),
    ..Default::default()
  };
  client
    .automations()
    .if_match(&source.etag)
    .update("aut_1", &update)
    .await
    .unwrap();
  client.automations().delete("aut_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      ("POST", "/v1/automations"),
      ("PATCH", "/v1/automations/aut_1"),
      ("DELETE", "/v1/automations/aut_1"),
    ],
  );

  let mut steps = automation_steps();
  for (step, field) in [("s3", "name"), ("s3", "conditions"), ("s5", "name")] {
    steps[step]["paths"][0].as_object_mut().unwrap().remove(field);
  }
  steps["s3"].as_object_mut().unwrap().remove("timeout_next");

  let requests = mock.requests();
  assert_eq!(
    requests[0].json(),
    json!({
      "name": "Welcome series",
      "trigger": automation()["trigger"],
      "steps": steps,
      "first_step_id": "s1",
      "exit": { "events": [{ "event": "order.completed" }] }
    })
  );
  assert_eq!(requests[0].header("idempotency-key"), Some("k1"));
  assert_eq!(
    requests[1].json(),
    json!({ "description": null, "steps": steps, "exit_waiting_contacts": true })
  );
  assert_eq!(requests[1].header("if-match"), Some("\"v1\""));
}

#[test]
fn decodes_automations() {
  use inboxjot::{AutomationCondition, AutomationStep, AutomationTrigger};

  let page: inboxjot::AutomationPage = serde_json::from_value(automation_page()).unwrap();
  let item = &page.data[0];
  assert_eq!(item.status, inboxjot::AutomationState::On);
  assert_eq!(item.description, None);
  assert_eq!(item.trigger_label.as_deref(), Some("user.created"));
  assert_eq!(
    item.trigger,
    Some(AutomationTrigger::Event { event: "user.created".into(), conditions: None })
  );
  assert_eq!(page.next_cursor.as_deref(), Some("cur_2"));

  let detail: inboxjot::AutomationDetail = serde_json::from_value(automation()).unwrap();
  assert_eq!(detail.workspace_id, "ws_1");
  assert_eq!(detail.first_step_id.as_deref(), Some("s1"));
  assert_eq!(detail.completed_count, 100);
  assert_eq!(detail.templates[0].preheader, "Here is how to start.");
  assert_eq!(detail.segments[0].kind, inboxjot::SegmentType::Static);
  assert_eq!(detail.step_stats["s1"].opened, 74);
  assert_eq!(detail.step_stats["s5"].paths, [30, 70]);
  assert_eq!(detail.problems[0].step_id, None);

  let exit = detail.exit.as_ref().unwrap();
  assert_eq!(exit.events.as_ref().unwrap()[0].event, "order.completed");
  assert_eq!(exit.conditions, None);

  let Some(AutomationTrigger::Event { conditions: Some(conditions), .. }) =
    &detail.trigger
  else {
    panic!("expected an event trigger, got {:?}", detail.trigger)
  };
  assert_eq!(conditions.matching, inboxjot::AutomationMatch::All);
  let AutomationCondition::Rule(rule) = &conditions.rules[0] else {
    panic!("expected a rule, got {:?}", conditions.rules[0])
  };
  assert_eq!(rule.operator, inboxjot::AutomationOperator::Is);
  assert_eq!(rule.value, Some(json!("pro")));
  let AutomationCondition::Group(group) = &conditions.rules[1] else {
    panic!("expected a group, got {:?}", conditions.rules[1])
  };
  assert_eq!(group.matching, inboxjot::AutomationMatch::Any);
  let AutomationCondition::Rule(counted) = &group.rules[1] else {
    panic!("expected a rule, got {:?}", group.rules[1])
  };
  assert_eq!(counted.value, Some(json!({ "count": 2, "days": 30 })));
  assert_eq!(counted.filter.as_ref().unwrap().rules.len(), 1);

  assert!(matches!(
    &detail.steps["s1"],
    AutomationStep::SendEmail { template_id: Some(id), next: Some(next), .. }
      if id == "tpl_1" && next == "s2"
  ));
  let AutomationStep::Wait { amount, unit, window: Some(window), .. } =
    &detail.steps["s2"]
  else {
    panic!("expected a wait step, got {:?}", detail.steps["s2"])
  };
  assert_eq!(*amount, 2);
  assert_eq!(*unit, inboxjot::AutomationWaitUnit::Days);
  assert_eq!(
    window.days,
    [inboxjot::AutomationWaitDay::Mon, inboxjot::AutomationWaitDay::Fri]
  );
  let AutomationStep::WaitForEvent { paths, on_timeout, timeout_next, .. } =
    &detail.steps["s3"]
  else {
    panic!("expected a wait for event step, got {:?}", detail.steps["s3"])
  };
  assert_eq!(paths[0].event, "order.completed");
  assert_eq!(*on_timeout, Some(inboxjot::AutomationTimeoutAction::Branch));
  assert_eq!(*timeout_next, None);
  assert!(matches!(
    &detail.steps["s4"],
    AutomationStep::CheckIf { paths, no: None, .. } if paths[0].name.as_deref() == Some("Pro")
  ));
  assert!(matches!(
    &detail.steps["s5"],
    AutomationStep::RandomSplit { paths, .. }
      if paths[0].percent == 30 && paths[1].name.is_none() && paths[1].next.is_none()
  ));
  assert!(matches!(
    &detail.steps["s6"],
    AutomationStep::UpdateContact { field, .. } if field == "plan"
  ));
  assert!(matches!(
    &detail.steps["s7"],
    AutomationStep::UpdateTopic {
      action: inboxjot::AutomationTopicAction::Subscribe,
      ..
    }
  ));
  assert!(matches!(
    &detail.steps["s8"],
    AutomationStep::UpdateSegment {
      action: inboxjot::AutomationSegmentAction::Remove,
      segment_id: None,
      ..
    }
  ));
  assert!(matches!(
    &detail.steps["s9"],
    AutomationStep::TrackEvent { data: Some(data), .. } if data["plan"] == "{{event.plan}}"
  ));

  let triggers = [
    (json!({ "type": "topic_subscribed", "topic_id": "top_1" }), "TopicSubscribed"),
    (json!({ "type": "segment_added", "segment_id": "seg_1" }), "SegmentAdded"),
    (json!({ "type": "segment_matched", "segment_id": "seg_1" }), "SegmentMatched"),
    (
      json!({
          "type": "date_property",
          "property": "renews_at",
          "offset_days": -3,
          "time": "09:00",
          "time_zone": "UTC"
      }),
      "DateProperty",
    ),
    (json!({ "type": "webhook", "url": "https://acme.dev" }), "Unknown"),
  ];
  for (trigger, name) in triggers {
    let trigger: AutomationTrigger = serde_json::from_value(trigger).unwrap();
    assert!(format!("{trigger:?}").starts_with(name), "{trigger:?}");
  }

  let mut draft = automation();
  draft["status"] = json!("archived");
  draft["trigger"] = json!(null);
  draft["exit"] = json!(null);
  draft["steps"] = json!({ "s1": { "id": "s1", "type": "send_sms", "next": null } });
  let detail: inboxjot::AutomationDetail = serde_json::from_value(draft).unwrap();
  assert_eq!(detail.status, inboxjot::AutomationState::Unknown);
  assert_eq!(detail.trigger, None);
  assert_eq!(detail.exit, None);
  assert_eq!(detail.steps["s1"], AutomationStep::Unknown);
}

#[tokio::test]
async fn returns_download_links_without_following_them() {
  let storage = start_mock(Vec::new()).await;
  let link = format!("{}/raw/msg_1.eml?sig=1", storage.url);
  let location: &'static str =
    Box::leak(format!("location: {link}\r\n").into_boxed_str());
  let mock =
    start_mock(vec![reply_with(302, location, ""), reply_with(302, location, "")]).await;
  let client = mock.client();
  let messages = client.messages();

  assert_eq!(messages.raw("msg_1").await.unwrap().url, link);
  assert_eq!(messages.attachment("msg_1", "att_1").await.unwrap().url, link);
  assert_routes(
    &mock,
    &[("GET", "/v1/messages/msg_1/raw"), ("GET", "/v1/messages/msg_1/attachments/att_1")],
  );
  assert_eq!(mock.requests()[0].header("authorization"), Some("Bearer ibx_test"));
  assert!(storage.requests().is_empty());
}

#[tokio::test]
async fn fails_a_download_without_a_link() {
  let mock = start_mock(vec![reply(302, "")]).await;

  let error = mock.client().messages().raw("msg_1").await.unwrap_err();

  assert!(matches!(error, Error::MissingDownloadLink));
}

#[tokio::test]
async fn refuses_an_id_that_changes_the_path() {
  let mock = start_mock(Vec::new()).await;
  let client = mock.client();

  let error = client.messages().attachment("msg_1", "..").await.unwrap_err();
  assert!(matches!(error, Error::InvalidId(id) if id == ".."));

  let error = client.inboxes().delete("").await.unwrap_err();
  assert!(matches!(error, Error::InvalidId(id) if id.is_empty()));

  assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn maps_blocked_pattern_methods_to_routes() {
  let pattern = json!({
      "id": "bpt_1",
      "pattern": "*@example.com",
      "description": "Competitor",
      "creator_name": null,
      "created_at": AT,
      "updated_at": AT
  });
  let mock = start_mock(replies(vec![
    json!({ "data": [pattern], "prev_cursor": null, "next_cursor": "c2" }),
    pattern.clone(),
    pattern.clone(),
    status_ok(),
  ]))
  .await;

  let client = mock.client();
  let params = inboxjot::ListBlockedPatterns {
    query: Some("example".into()),
    sort: Some(inboxjot::BlockedPatternSort::Pattern),
    direction: Some(inboxjot::SortDirection::Asc),
    after: Some("c1".into()),
    before: Some("c0".into()),
    per_page: Some(10),
  };
  let create = inboxjot::CreateBlockedPattern {
    pattern: "*@example.com".into(),
    description: Some("Competitor".into()),
  };
  let clear = inboxjot::UpdateBlockedPattern { description: Some(None) };

  let page = client.blocked_patterns().list(&params).await.unwrap();
  assert_eq!(page.data[0].description.as_deref(), Some("Competitor"));
  assert_eq!(page.next_cursor.as_deref(), Some("c2"));
  let patterns = client.blocked_patterns().idempotency_key("k1");
  assert_eq!(patterns.create(&create).await.unwrap().id, "bpt_1");
  patterns.update("bpt_1", &clear).await.unwrap();
  patterns.delete("bpt_1").await.unwrap();

  assert_routes(
    &mock,
    &[
      (
        "GET",
        "/v1/blocked-patterns?query=example&sort=pattern&direction=asc&after=c1&before=c0&per_page=10",
      ),
      ("POST", "/v1/blocked-patterns"),
      ("PATCH", "/v1/blocked-patterns/bpt_1"),
      ("DELETE", "/v1/blocked-patterns/bpt_1"),
    ],
  );

  let requests = mock.requests();
  assert_eq!(
    requests[1].json(),
    json!({ "pattern": "*@example.com", "description": "Competitor" })
  );
  assert_eq!(requests[2].json(), json!({ "description": null }));
  for request in &requests[1..] {
    assert_eq!(request.header("idempotency-key"), Some("k1"));
  }
}
