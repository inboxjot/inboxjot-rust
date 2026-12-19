use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::SortDirection;

/// The events sent to webhooks, and each try. Get it with
/// [`Inboxjot::webhook_deliveries`].
#[derive(Clone, Debug)]
pub struct WebhookDeliveries<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> WebhookDeliveries<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the webhook deliveries of the workspace.
  pub async fn list(
    &self,
    params: &ListWebhookDeliveries,
  ) -> Result<WebhookDeliveryPage> {
    let path = ["v1", "webhook-deliveries"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Gets a delivery with its request and every try.
  pub async fn get(&self, delivery_id: &str) -> Result<WebhookDeliveryDetail> {
    let path = ["v1", "webhook-deliveries", delivery_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Queues the same event again as a new delivery, with the same payload. The
  /// result holds the id of the new delivery, not of the one you replayed.
  pub async fn replay(&self, delivery_id: &str) -> Result<QueuedWebhookDelivery> {
    let path = ["v1", "webhook-deliveries", delivery_id, "replay"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filters and the page of [`WebhookDeliveries::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListWebhookDeliveries {
  /// One webhook id or a comma-separated list. Keeps the deliveries to these
  /// webhooks.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub endpoint_id: Option<String>,
  /// One event type or a comma-separated list, such as
  /// `email.delivered,email.bounced`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub event_type: Option<String>,
  /// `succeeded`, `retrying` or `failed`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  /// A delivery id, an event id (`evt_…`) or an email id (`eml_…`). Keeps the
  /// deliveries that match it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// The sort direction. The API default is `desc`, newest first.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many deliveries to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// A webhook delivery in a list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WebhookDeliveryListItem {
  /// The delivery id.
  pub delivery_id: String,
  /// The event id, also in the payload.
  pub event_id: String,
  /// The event type.
  pub event_type: String,
  /// The webhook the event went to.
  pub endpoint_id: String,
  /// The name of the webhook. `None` when the webhook is deleted.
  pub endpoint_name: Option<String>,
  /// The email the event is about.
  pub email_id: String,

  /// The HTTP status your endpoint answered.
  pub status: i32,
  /// Which try this was.
  pub attempt: i32,
  /// How long the answer took, in milliseconds.
  pub duration_ms: i32,

  /// When the event was first sent.
  pub created_at: String,
  /// When it was last tried.
  pub last_attempt_at: String,
  /// When it is tried again, if it failed.
  pub next_attempt_at: Option<String>,
}

/// A page of webhook deliveries.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WebhookDeliveryPage {
  /// The deliveries on this page.
  pub data: Vec<WebhookDeliveryListItem>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// A webhook delivery with its request and every try.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WebhookDeliveryDetail {
  /// The delivery id.
  pub delivery_id: String,
  /// The event id, also in the payload.
  pub event_id: String,
  /// The event type.
  pub event_type: String,
  /// The email the event is about.
  pub email_id: String,

  /// The webhook the event went to.
  pub endpoint_id: String,
  /// The name of the webhook. `None` when the webhook is deleted.
  pub endpoint_name: Option<String>,
  /// The URL of the webhook. `None` when the webhook is deleted.
  pub endpoint_url: Option<String>,

  /// The JSON body that was sent. Empty when it is past the retention period.
  pub payload: String,
  /// The headers of the request.
  pub headers: WebhookDeliveryHeaders,
  /// Every try, oldest first.
  pub attempts: Vec<WebhookDeliveryAttempt>,

  /// When the event was first sent.
  pub created_at: String,
  /// When it is tried again, if it failed.
  pub next_attempt_at: Option<String>,
}

/// The headers of a webhook request.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WebhookDeliveryHeaders {
  /// The `Content-Type` header. Always `application/json`.
  #[serde(rename = "Content-Type")]
  pub content_type: String,
  /// The `User-Agent` header. Always `Inboxjot-Webhooks/1.0`.
  #[serde(rename = "User-Agent")]
  pub user_agent: String,
  /// The `webhook-id` header: the event id.
  #[serde(rename = "webhook-id")]
  pub webhook_id: String,
  /// The `webhook-timestamp` header: the Unix time of the last try, in seconds.
  #[serde(rename = "webhook-timestamp")]
  pub webhook_timestamp: String,
  /// The `webhook-signature` header: the signature of the payload. Empty when the
  /// payload is past the retention period.
  #[serde(rename = "webhook-signature")]
  pub webhook_signature: String,
}

/// One try of a webhook delivery.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WebhookDeliveryAttempt {
  /// Which try this was, from 1.
  pub attempt: i32,
  /// The HTTP status your endpoint answered. `0` when it did not answer.
  pub status: i32,
  /// How long the answer took, in milliseconds.
  pub duration_ms: i32,
  /// Why the try failed. Empty when it succeeded.
  pub error: String,
  /// The body your endpoint answered. A long body is cut short.
  pub response_body: String,
  /// When the try was made.
  pub attempted_at: String,
}

/// A webhook delivery that waits in the queue.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct QueuedWebhookDelivery {
  /// The id of the queued delivery.
  pub delivery_id: String,
}
