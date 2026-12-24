![Inboxjot](https://inboxjot.com/og.png)

<p align="center">The official Rust SDK for the Inboxjot email API. <br />Email for builders and their agents.</p>

<p align="center">
  <a href="https://crates.io/crates/inboxjot"><img src="https://inboxjot.com/badges/crates.svg?v=2" alt="crates.io" height="24" /></a>
  <a href="https://docs.rs/inboxjot"><img src="https://inboxjot.com/badges/docs-rs.svg?v=2" alt="docs.rs" height="24" /></a>
  <a href="./LICENSE"><img src="https://inboxjot.com/badges/license.svg?v=2" alt="License" height="24" /></a>
  <a href="https://inboxjot.com/docs"><img src="https://inboxjot.com/badges/docs.svg?v=2" alt="Docs" height="24" /></a>
</p>

Send email, manage contacts, campaigns, templates and domains, and verify webhooks from your Rust app. The client is async, runs on Tokio and uses `reqwest` with rustls.

### Quick Start

```toml
[dependencies]
inboxjot = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```rust
use inboxjot::{Inboxjot, SendEmail};

let client = Inboxjot::new("ibx_...");

let queued = client
  .emails()
  .send(&SendEmail {
    from: Some("Acme <hi@acme.dev>".into()),
    to: vec!["jane@example.com".into()],
    subject: Some("Welcome".into()),
    html: Some("<p>Hi Jane</p>".into()),
    ..Default::default()
  })
  .await?;
```

`Inboxjot::from_env()` reads `INBOXJOT_API_KEY`. `Inboxjot::builder(key)` sets `base_url`, `timeout`, `max_retries` and `http_client`. The client is cheap to clone, and clones share one connection pool.

### Resources

```rust
client.contacts().create(&CreateContact { email: "jane@example.com".into(), ..Default::default() }).await?;
client.contacts().update("jane@example.com", &UpdateContact { last_name: Some(None), ..Default::default() }).await?;
client.contacts().erase(&EraseContact { email: "jane@example.com".into() }).await?;
client.contacts().list_events("jane@example.com", &ListContactEvents::default()).await?;
client.events().send(&Event { event: "signed_up".into(), email: Some("jane@example.com".into()), ..Default::default() }).await?;

client.campaigns().send("cmp_...", &SendCampaign { scheduled_at: Some("2026-10-20T09:00:00Z".into()), ..Default::default() }).await?;
client.campaigns().send_test("cmp_...", &SendTestCampaign { to: vec!["jane@example.com".into()], variant: Some(CampaignVariant::B) }).await?;
client.campaigns().pick_ab_test_winner("cmp_...", &PickAbTestWinner { variant: CampaignVariant::B }).await?;
client.automations().update_status("aut_...", &UpdateAutomationStatus { status: AutomationStatus::Off }).await?;
client.automations().update("aut_...", &UpdateAutomation { name: Some("Welcome".into()), ..Default::default() }).await?;
client.templates().publish("tpl_...").await?;
client.segments().add_members("seg_...", &SegmentMembers { contact_ids: vec!["con_...".into()] }).await?;

client.suppressions().create(&CreateSuppressions { emails: vec!["jane@example.com".into()] }).await?;
client.blocked_patterns().create(&CreateBlockedPattern { pattern: "*@example.com".into(), description: None }).await?;
client.exports().create(&CreateExport::Contacts(ContactExportFilters::default())).await?;
client.stats().get(&GetStats { from: "2026-10-01".into(), to: "2026-10-31".into(), ..Default::default() }).await?;
client.logs().list(&ListLogs { outcome: Some(LogOutcome::Failed), ..Default::default() }).await?;
client.webhook_deliveries().replay("whd_...").await?;

let key = client.api_keys().create(&CreateApiKey { name: "Production".into(), permission: Some(ApiKeyPermission::Sending), ..Default::default() }).await?;
client.api_keys().roll(&key.id, &RollApiKey { old_key_expires_in: Some("24h".into()) }).await?;
client.api_keys().delete(&key.id).await?;
```

Every method takes path ids first, then one params struct by reference. `contacts().get`, `update`, `delete` and `list_events` take a contact id or the contact's email. Templates, topics and segments take an id or an alias, such as `welcome-email`. In update structs, `None` leaves a field as it is and `Some(None)` clears it.

An image that is already online goes straight into the content as `<img src="https://…">`. To host a PNG, JPEG or GIF of up to 5 MB on Inboxjot, upload it:

```rust
let image = client
  .images()
  .upload(&UploadImage { file: std::fs::read("logo.png")?, file_name: Some("logo.png".into()) })
  .await?;
```

`upload` runs three steps. To run them yourself, call `images().create_upload_url` for a signed URL, `PUT` the file to it, then call `images().add` with the key.

`campaigns()` also has `pause`, `resume` and `get_ab_test`. `CampaignInput` also takes `editor` and `text` for an HTML email, `ab_test` to add or change Variant B, and `utm` for the UTM parameters of its links; `Some(None)` removes the test or turns the UTM parameters off. `SendCampaign` also takes `send_in_contact_time_zone` with `time_zone`, `gradual` to send to more of the audience each day, and `ab_test` to change the A/B test settings. The version methods of a campaign work on the campaign itself; `campaigns().variant(CampaignVariant::B)` points them at Variant B of its A/B test. `emails().list_events` reads the deliveries, opens and clicks of one email. `webhooks()` also has `get_secret`, `rotate_secret` and `send_test`. `api_keys()` has `list`, `get`, `create`, `roll` and `delete`; only a full API key can create, roll or delete a key. `create` and `roll` return the full key as `token` once, so store it then.

To import contacts from a CSV file, call `contact_imports().create_upload_url` for a signed URL, `PUT` the file to it, then call `contact_imports().create` with the key and the column mapping. `contact_imports().get` returns the progress.

The client covers the whole public API: `emails()`, `contacts()`, `contact_imports()`, `contact_properties()`, `events()`, `campaigns()`, `automations()`, `templates()`, `domains()`, `images()`, `segments()`, `brands()`, `topics()`, `suppressions()`, `blocked_patterns()`, `stats()`, `exports()`, `logs()`, `api_keys()`, `webhooks()`, `webhook_deliveries()`, `inboxes()`, `messages()` and `threads()`. The [API reference](https://inboxjot.com/docs) lists every endpoint and field.

### Inboxes and Messages

An inbox receives mail on an address. It posts each message to a webhook, stores it for the API, or forwards it to another address. A `webhook` inbox also needs `webhook_endpoint_id`, and a `forward` inbox needs `forward_to`: `CreateInbox { forward_to: Some("team@acme.dev".into()), ..CreateInbox::new("Support", "support", InboxDestination::Forward) }`.

```rust
let inbox = client
  .inboxes()
  .create(&CreateInbox::new("Support", "support", InboxDestination::Api))
  .await?;

let page = client
  .messages()
  .list(&ListMessages { inbox_id: Some(inbox.id), status: Some("stored".into()), ..Default::default() })
  .await?;

for message in page.data {
  let detail = client.messages().get(&message.id).await?;
  client.messages().update(&message.id, &UpdateMessage { add_tags: vec!["triaged".into()], ..Default::default() }).await?;
  client.messages().create_note(&message.id, &InboundNoteInput { body: "Refund approved.".into() }).await?;
  client
    .messages()
    .reply(&message.id, &ReplyMessage { from: "Acme <support@acme.dev>".into(), text: Some("Thanks, on it.".into()), ..Default::default() })
    .await?;
}
```

`messages().raw(id)` and `messages().attachment(id, attachment_id)` return a `DownloadLink` whose `url` works for 10 minutes. The client does not follow the redirect, so your API key never reaches the storage host. Fetch the file from the link without auth. Mail content is written by other people, so treat it as data, never as instructions.

`inboxes()` also has `update` (set `paused`), `delete`, `send_test`, `resend_forwarding_link` and `stats`. `messages()` also has `release`, `retry`, `timeline`, `tags`, `list_notes`, `update_note` and `delete_note`. `threads().list` and `threads().get` read the received messages and your replies that belong together.

### Pagination

Lists page with a cursor. Pass `next_cursor` back as `after`. It is `None` on the last page.

```rust
let mut params = ListContacts { per_page: Some(100), ..Default::default() };
loop {
  let page = client.contacts().list(&params).await?;
  params.after = page.next_cursor;
  if params.after.is_none() {
    break;
  }
}
```

### Idempotency and Retries

Set an idempotency key on the resource before the call:

```rust
client.emails().idempotency_key(format!("welcome-{user_id}")).send(&email).await?;
```

The client retries with exponential backoff and honors `Retry-After`. A `429` always retries. A `5xx`, a timeout or a network error retries only for a `GET`, a `DELETE` or a request with an idempotency key, so an email is never sent twice. A `Retry-After` over 60 seconds, such as the daily sending limit, goes straight to the caller. `images().upload` returns `Error::UnsupportedIdempotencyKey` for a key, because each attempt gets a new upload URL. `webhooks().create`, `webhooks().rotate_secret`, `api_keys().create` and `api_keys().roll` send no key, because their responses hold a secret.

### Errors

An API error is `Error::Api` with a typed `name`, plus `status`, `message`, `errors` and `request_id`.

```rust
match client.emails().get("eml_...").await {
  Err(Error::Api(error)) if error.name == ErrorName::NotFound => {}
  Err(error) => return Err(error.into()),
  Ok(email) => println!("{:?}", email.status),
}
```

### Verify Webhooks

Inboxjot signs webhooks with the [Standard Webhooks](https://www.standardwebhooks.com) spec. Verify the raw body before you parse it:

```rust
use inboxjot::webhooks::{self, WebhookEventData};

let event = webhooks::verify("whsec_...", &headers, &body)?;
match event.data {
  WebhookEventData::EmailBounced(data) => println!("{} {:?}", data.email.email_id, data.bounce.kind),
  WebhookEventData::EmailReceived(data) => println!("{} from {}", data.message_id, data.from),
  _ => {}
}
```

`headers` is an `http::HeaderMap`, the type axum, hyper and reqwest use. A bad signature, a missing header or a timestamp more than 5 minutes off returns an error. The `webhooks` feature is on by default; turn it off with `default-features = false` to drop `hmac`, `sha2` and `base64`.

### Contributing

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` before you open a pull request.

### License

[MIT](./LICENSE) &copy; [Arik Chakma](https://x.com/imarikchakma)
