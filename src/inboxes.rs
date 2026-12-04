use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::StatusOk;

/// Addresses that receive mail. Get it with [`Inboxjot::inboxes`].
#[derive(Clone, Debug)]
pub struct Inboxes<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Inboxes<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the inboxes of the workspace.
  pub async fn list(&self, params: &ListInboxes) -> Result<InboxPage> {
    let path = ["v1", "inboxes"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Creates an inbox. A `forward` inbox waits until someone at `forward_to` confirms.
  pub async fn create(&self, inbox: &CreateInbox) -> Result<Inbox> {
    let path = ["v1", "inboxes"];
    self.client.send(Method::POST, &path, Some(inbox), self.key()).await
  }

  /// Gets an inbox.
  pub async fn get(&self, inbox_id: &str) -> Result<Inbox> {
    let path = ["v1", "inboxes", inbox_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Changes an inbox. Set `paused` to stop or start delivery.
  pub async fn update(&self, inbox_id: &str, inbox: &UpdateInbox) -> Result<Inbox> {
    let path = ["v1", "inboxes", inbox_id];
    self.client.send(Method::PATCH, &path, Some(inbox), self.key()).await
  }

  /// Deletes an inbox. Its messages stay.
  pub async fn delete(&self, inbox_id: &str) -> Result<StatusOk> {
    let path = ["v1", "inboxes", inbox_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  /// Sends a test message to an inbox.
  pub async fn send_test(&self, inbox_id: &str) -> Result<StatusOk> {
    let path = ["v1", "inboxes", inbox_id, "test"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Sends the confirmation link of a `forward` inbox again.
  pub async fn resend_forwarding_link(&self, inbox_id: &str) -> Result<Inbox> {
    let path = ["v1", "inboxes", inbox_id, "forwarding", "resend"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Gets the daily counts of received mail.
  pub async fn stats(&self, params: &GetInboundStats) -> Result<InboundStatsReport> {
    let path = ["v1", "inbound", "stats"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filter and the page of [`Inboxes::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListInboxes {
  /// Text to find in the inbox name or address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub search: Option<String>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many inboxes to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The new inbox of [`Inboxes::create`]. Start from [`CreateInbox::new`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CreateInbox {
  /// The inbox name, 1 to 100 characters.
  pub name: String,
  /// The part before the @, or `*` to catch every address on the host.
  pub local_part: String,
  /// Where each message goes.
  pub destination: InboxDestination,

  /// A receiving domain of the workspace. `None` uses the shared address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub domain_id: Option<String>,
  /// The webhook of a `webhook` inbox.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub webhook_endpoint_id: Option<String>,
  /// The address a `forward` inbox sends mail to.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub forward_to: Option<String>,
}

impl CreateInbox {
  /// Starts an inbox with its required fields. Set `webhook_endpoint_id` for a
  /// `webhook` inbox and `forward_to` for a `forward` inbox.
  pub fn new(
    name: impl Into<String>,
    local_part: impl Into<String>,
    destination: InboxDestination,
  ) -> Self {
    Self {
      name: name.into(),
      local_part: local_part.into(),
      destination,
      domain_id: None,
      webhook_endpoint_id: None,
      forward_to: None,
    }
  }
}

/// The changes of [`Inboxes::update`]. `None` keeps a field, and `Some(None)` clears it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[allow(clippy::option_option)]
pub struct UpdateInbox {
  /// The inbox name, 1 to 100 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// The part before the @, or `*` to catch every address on the host.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub local_part: Option<String>,
  /// A receiving domain of the workspace. `Some(None)` moves to the shared address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub domain_id: Option<Option<String>>,

  /// Where each message goes.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub destination: Option<InboxDestination>,
  /// The webhook of a `webhook` inbox.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub webhook_endpoint_id: Option<Option<String>>,
  /// The address a `forward` inbox sends mail to. A new address gets a new link.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub forward_to: Option<Option<String>>,

  /// `true` keeps new mail in the inbox. `false` delivers the kept mail.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub paused: Option<bool>,
}

/// Where an inbox sends each message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboxDestination {
  /// Posts each message to one webhook.
  Webhook,
  /// Stores each message for the API to fetch.
  Api,
  /// Sends each message on to another address.
  Forward,
  /// A destination this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// Whether an inbox receives mail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboxStatus {
  /// Receives and delivers mail.
  Receiving,
  /// Keeps new mail without delivering it.
  Paused,
  /// Waits for the forward to be approved or confirmed.
  Pending,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// Whether the forward address of an inbox is approved and confirmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboxForwardStatus {
  /// An AI tool set the forward, and the member who connected it has not approved it yet.
  AwaitingApproval,
  /// Nobody clicked the confirmation link yet.
  Pending,
  /// The forward address is confirmed.
  Confirmed,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// An address that receives mail.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Inbox {
  /// The inbox id, such as `inb_…`.
  pub id: String,
  /// The inbox name.
  pub name: String,
  /// The part before the @, or `*` for every address on the host.
  pub local_part: String,
  /// The receiving domain. `None` for the shared address.
  pub domain_id: Option<String>,
  /// The full address, such as `support@inbound.acme.dev`.
  pub address: String,
  /// The host after the @.
  pub host: String,

  /// Where each message goes.
  pub destination: InboxDestination,
  /// The webhook of a `webhook` inbox.
  pub webhook_endpoint: Option<InboxWebhookEndpoint>,
  /// The address a `forward` inbox sends mail to.
  pub forward_to: Option<String>,
  /// Whether the forward address is confirmed. `None` for other inboxes.
  pub forward_status: Option<InboxForwardStatus>,
  /// The member who must approve a forward set by an AI tool. `None` unless
  /// `forward_status` is `AwaitingApproval`.
  pub forward_approver: Option<InboxForwardApprover>,

  /// Whether the inbox receives mail.
  pub status: InboxStatus,
  /// When receiving was paused.
  pub paused_at: Option<String>,
  /// The member who paused it. `None` when an API key paused it.
  pub paused_by: Option<InboxPausedBy>,

  /// Counts over the last 30 days.
  pub stats: InboxStats,
  /// When it was created.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// The webhook of a `webhook` inbox.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboxWebhookEndpoint {
  /// The webhook id.
  pub id: String,
  /// The webhook name. `None` when the key cannot read webhooks.
  pub name: Option<String>,
  /// The URL it posts to. `None` when the key cannot read webhooks.
  pub url: Option<String>,
}

/// The member who must approve a forward set by an AI tool.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboxForwardApprover {
  /// The user id.
  pub id: String,
  /// The user name.
  pub name: String,
}

/// The member who paused an inbox.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboxPausedBy {
  /// The user id.
  pub id: String,
  /// The user name.
  pub name: String,
}

/// The counts of an inbox.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboxStats {
  /// Messages received in the last 30 days.
  pub received: u64,
  /// Messages whose webhook failed.
  pub failed: u64,
  /// Messages held as spam or a virus.
  pub held: u64,
  /// When the last message arrived.
  pub last_message_at: Option<String>,
  /// Messages received in the last 24 hours.
  pub received_last_day: u64,
  /// Messages from the last 24 hours that reached the app.
  pub delivered_last_day: u64,
  /// Messages from the last 24 hours held as spam.
  pub spam_last_day: u64,
  /// The mean time from receipt to delivery over the last 24 hours, in milliseconds.
  pub avg_delivery_ms: Option<u64>,
}

/// A page of inboxes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboxPage {
  /// The inboxes on this page.
  pub data: Vec<Inbox>,
  /// How many inboxes the workspace has, across every page.
  pub total: u64,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// The range of [`Inboxes::stats`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct GetInboundStats {
  /// The first day, as `YYYY-MM-DD`.
  pub from: String,
  /// The last day, as `YYYY-MM-DD`. The range is 1 to 400 days.
  pub to: String,

  /// The IANA time zone of the days. The API default is `UTC`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tz: Option<String>,
  /// Counts only the messages that reached this inbox.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub inbox_id: Option<String>,
  /// `true` adds the counts of the period before the range in `previous`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub compare: Option<bool>,
}

/// The daily counts of received mail.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundStatsReport {
  /// The first day of the range.
  pub from: String,
  /// The last day of the range.
  pub to: String,
  /// The time zone of the days.
  pub tz: String,
  /// The counts of each day.
  pub stats: Vec<InboundDailyStat>,
  /// The totals of the range.
  pub total: InboundStatTotals,
  /// The counts of the period before. `None` unless `compare` is `true`.
  pub previous: Option<InboundPreviousStats>,
  /// When the counts were read.
  pub refreshed_at: String,
}

/// The counts of one day.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundDailyStat {
  /// The day, as `YYYY-MM-DD` in the time zone of the report.
  pub day: String,
  /// The counts of the day.
  #[serde(flatten)]
  pub totals: InboundStatTotals,
}

/// Counts of received mail.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundStatTotals {
  /// Messages received.
  pub received: u64,
  /// Messages that reached the app.
  pub delivered: u64,
  /// Messages posted to a webhook.
  pub webhook: u64,
  /// Messages stored for the API.
  pub api: u64,
  /// Messages forwarded to another address.
  pub forwarded: u64,
  /// Messages held as spam.
  pub spam: u64,
  /// Messages held for a virus.
  pub virus: u64,
  /// Messages that failed DMARC.
  pub auth_failed: u64,
  /// Messages whose webhook failed after every retry.
  pub failed: u64,
  /// Messages rejected for their size or attachment count.
  pub rejected: u64,
  /// Inboxes with at least one message.
  pub active_inboxes: u64,
}

/// The counts of the period before the range.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundPreviousStats {
  /// The first day of the previous period.
  pub from: String,
  /// The last day of the previous period.
  pub to: String,
  /// The counts of each day.
  pub stats: Vec<InboundDailyStat>,
  /// The totals of the previous period.
  pub total: InboundStatTotals,
}
