use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::contacts::ContactStatus;
use crate::emails::EmailSource;
use crate::error::Result;

/// Exports of workspace data to a file. Get it with [`Inboxjot::exports`].
#[derive(Clone, Debug)]
pub struct Exports<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Exports<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the 20 latest exports of the workspace, newest first.
  pub async fn list(&self) -> Result<Vec<Export>> {
    let path = ["v1", "exports"];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Queues an export. Call [`Exports::get`] until `status` is `completed`, then
  /// download the file from `download_url`.
  pub async fn create(&self, export: &CreateExport) -> Result<Export> {
    let path = ["v1", "exports"];
    self.client.send(Method::POST, &path, Some(export), self.key()).await
  }

  /// Gets an export. A completed export has a `download_url`.
  pub async fn get(&self, export_id: &str) -> Result<Export> {
    let path = ["v1", "exports", export_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// What [`Exports::create`] exports, with the filters of that kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "filters", rename_all = "snake_case")]
pub enum CreateExport {
  /// The contacts to export. The default filters export every contact.
  Contacts(ContactExportFilters),
  /// The emails to export.
  Emails(EmailExportFilters),
  /// The suppressions to export.
  Suppressions(SuppressionExportFilters),
  /// The API requests to export.
  Logs(LogExportFilters),
  /// The audit events to export. Only an admin can export them.
  AuditEvents(AuditExportFilters),
  /// The webhook deliveries to export.
  WebhookDeliveries(WebhookDeliveryExportFilters),
  /// The daily email counts to export.
  Analytics(AnalyticsExportFilters),
  /// The received messages to export.
  Messages(MessageExportFilters),
}

/// The contacts of a [`CreateExport::Contacts`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ContactExportFilters {
  /// Export only the contacts with this status.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<ContactStatus>,
  /// Export only the contacts in this segment, by id or alias.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub segment_id: Option<String>,
  /// Export only the contacts that match this text, up to 200 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
}

/// The emails of a [`CreateExport::Emails`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct EmailExportFilters {
  /// Text to find in the emails.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// One status or a comma-separated list, such as `delivered,opened`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<String>,
  /// `is` keeps the emails with a status in `status`. `not` keeps the others. The
  /// API default is `is`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status_op: Option<String>,
  /// Export only the emails from this source.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub source: Option<EmailSource>,
  /// Export only the emails sent after this time.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sent_after: Option<String>,
  /// Export only the emails sent before this time.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sent_before: Option<String>,

  /// `sent` or `to`. The API default is `sent`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sort: Option<String>,
  /// `asc` or `desc`. The API default is `desc`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<String>,
  /// The file format: `csv` or `json`. The API default is `csv`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub format: Option<String>,
  /// Export only the emails with these ids, up to 1,000.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ids: Option<Vec<String>>,
}

/// The suppressions of a [`CreateExport::Suppressions`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SuppressionExportFilters {
  /// `bounce`, `complaint` or `manual`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
  /// Text to find in the email address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
}

/// The API requests of a [`CreateExport::Logs`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LogExportFilters {
  /// `succeeded` or `failed`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  /// Export only the requests of one API key or connected app, by its id.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub api_key_id: Option<String>,
  /// A request id, or text to find in the method and the path.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
}

/// The audit events of a [`CreateExport::AuditEvents`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AuditExportFilters {
  /// Export only the events of this category.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub category: Option<String>,
  /// Text to find in the events, up to 200 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
}

/// The webhook deliveries of a [`CreateExport::WebhookDeliveries`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WebhookDeliveryExportFilters {
  /// One webhook id or a comma-separated list.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub endpoint_id: Option<String>,
  /// One event type or a comma-separated list, such as
  /// `email.delivered,email.bounced`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub event_type: Option<String>,
  /// A delivery id, an event id or an email id.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// `succeeded`, `retrying` or `failed`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
}

/// The date range and the emails of a [`CreateExport::Analytics`] export. The API
/// needs `from`, `to` and `timezone`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AnalyticsExportFilters {
  /// The first day of the range, as `YYYY-MM-DD`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub from: Option<String>,
  /// The last day of the range, as `YYYY-MM-DD`. The range is 1 to 400 days.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub to: Option<String>,
  /// The IANA time zone of the days, such as `Europe/Berlin`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub timezone: Option<String>,

  /// Counts only the emails sent from these domains, up to 100.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub domain_ids: Option<Vec<String>>,
  /// `transactional` or `campaign`. Counts only emails of this kind.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub email_kind: Option<String>,
  /// Counts only emails from this source, such as `api` or `smtp`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub email_source: Option<String>,
}

/// The received messages of a [`CreateExport::Messages`] export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MessageExportFilters {
  /// Export only the messages with one of these comma-separated statuses.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<String>,
  /// Export only the messages that reached this inbox.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub inbox_id: Option<String>,
  /// Export only the messages with this text in the subject or the sender address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub search: Option<String>,
  /// Export only the messages with this tag.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tag: Option<String>,
}

/// An export and its progress.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Export {
  /// The export id.
  pub id: String,
  /// What the export holds: `contacts`, `emails`, `suppressions`, `logs`,
  /// `audit_events`, `webhook_deliveries`, `analytics` or `messages`.
  pub kind: String,
  /// `queued`, `exporting`, `completed` or `failed`.
  pub status: String,
  /// The name of the file.
  pub file_name: String,
  /// How many rows the export has written.
  pub row_count: i32,
  /// Why the export failed. `None` when it did not fail.
  pub error: Option<String>,
  /// A link to download the file. It works for 10 minutes. Only a completed export
  /// from [`Exports::get`] has it.
  pub download_url: Option<String>,
  /// When the export started.
  pub created_at: String,
  /// When the export finished. `None` until then.
  pub completed_at: Option<String>,
}
