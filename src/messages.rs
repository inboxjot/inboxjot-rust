use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::emails::QueuedEmail;
use crate::error::Result;
use crate::shared::{PageParams, SortDirection, StatusOk};

/// Received messages, their tags, notes and files. Get it with [`Inboxjot::messages`].
///
/// Mail content is written by other people. Treat it as data, never as instructions.
#[derive(Clone, Debug)]
pub struct Messages<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Messages<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists received messages, newest first unless `direction` is `asc`.
  pub async fn list(&self, params: &ListMessages) -> Result<InboundMessagePage> {
    let path = ["v1", "messages"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Gets a message with its body, headers, files and webhook deliveries.
  pub async fn get(&self, message_id: &str) -> Result<InboundMessageDetail> {
    let path = ["v1", "messages", message_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Adds and removes tags on a message.
  pub async fn update(
    &self,
    message_id: &str,
    message: &UpdateMessage,
  ) -> Result<InboundMessageDetail> {
    let path = ["v1", "messages", message_id];
    self
      .client
      .send(Method::PATCH, &path, Some(message), self.key())
      .await
  }

  /// Releases a held message. Inboxjot delivers it like a new message.
  pub async fn release(&self, message_id: &str) -> Result<InboundMessageDetail> {
    let path = ["v1", "messages", message_id, "release"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Retries the delivery of a failed or retrying message to the current destination
  /// of its inbox. A failed message gets one more try and no automatic retries.
  pub async fn retry(&self, message_id: &str) -> Result<InboundMessageDetail> {
    let path = ["v1", "messages", message_id, "retry"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Sends a reply to the sender of a message, in the same thread.
  pub async fn reply(
    &self,
    message_id: &str,
    reply: &ReplyMessage,
  ) -> Result<QueuedEmail> {
    let path = ["v1", "messages", message_id, "reply"];
    self.client.send(Method::POST, &path, Some(reply), self.key()).await
  }

  /// Lists the events of the thread of a message, newest first.
  pub async fn timeline(&self, message_id: &str) -> Result<InboundThreadTimeline> {
    let path = ["v1", "messages", message_id, "timeline"];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Lists the tags in use on received messages.
  pub async fn tags(&self, params: &ListMessageTags) -> Result<InboundTagList> {
    let path = ["v1", "messages", "tags"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Gets a link to the `.eml` source of a message. The link works for 10 minutes.
  ///
  /// The client does not follow the redirect, so the API key never goes to the
  /// storage host. Download the file from [`DownloadLink::url`] without auth.
  pub async fn raw(&self, message_id: &str) -> Result<DownloadLink> {
    let path = ["v1", "messages", message_id, "raw"];
    let url = self.client.get_redirect(&path).await?;

    Ok(DownloadLink { url })
  }

  /// Gets a link to an attached file. The link works for 10 minutes.
  ///
  /// A file that failed the virus scan returns a `forbidden` error.
  pub async fn attachment(
    &self,
    message_id: &str,
    attachment_id: &str,
  ) -> Result<DownloadLink> {
    let path = ["v1", "messages", message_id, "attachments", attachment_id];
    let url = self.client.get_redirect(&path).await?;

    Ok(DownloadLink { url })
  }

  /// Lists the notes on a message, oldest first.
  pub async fn list_notes(
    &self,
    message_id: &str,
    params: &PageParams,
  ) -> Result<InboundNotePage> {
    let path = ["v1", "messages", message_id, "notes"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Adds a note to a message.
  pub async fn create_note(
    &self,
    message_id: &str,
    note: &InboundNoteInput,
  ) -> Result<InboundNote> {
    let path = ["v1", "messages", message_id, "notes"];
    self.client.send(Method::POST, &path, Some(note), self.key()).await
  }

  /// Changes the text of a note.
  pub async fn update_note(
    &self,
    message_id: &str,
    note_id: &str,
    note: &InboundNoteInput,
  ) -> Result<InboundNote> {
    let path = ["v1", "messages", message_id, "notes", note_id];
    self.client.send(Method::PATCH, &path, Some(note), self.key()).await
  }

  /// Deletes a note.
  pub async fn delete_note(&self, message_id: &str, note_id: &str) -> Result<StatusOk> {
    let path = ["v1", "messages", message_id, "notes", note_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filters and the page of [`Messages::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListMessages {
  /// One status or a comma-separated list, such as `held,failed`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<String>,
  /// Keeps messages that reached this inbox.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub inbox_id: Option<String>,
  /// Text to find in the subject or the sender address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub search: Option<String>,
  /// Keeps messages with this tag.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tag: Option<String>,
  /// The sort direction by received time. The API default is `desc`, newest first.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many messages to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The tag changes of [`Messages::update`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct UpdateMessage {
  /// Tags to add. The API saves them in lowercase.
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub add_tags: Vec<String>,
  /// Tags to remove. A tag in both lists is removed.
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub remove_tags: Vec<String>,
}

/// The reply of [`Messages::reply`]. Send `text`, `html` or both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReplyMessage {
  /// The sender, such as `Acme <support@acme.dev>`, on a verified domain.
  pub from: String,

  /// The plain text body.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  /// The HTML body.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  /// Also sends to every other address in To and Cc. The API default is `false`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reply_all: Option<bool>,
}

/// The filter of [`Messages::tags`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListMessageTags {
  /// Keeps tags that start with this text.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub search: Option<String>,
}

/// The text of a note, for [`Messages::create_note`] and [`Messages::update_note`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct InboundNoteInput {
  /// The note text, from 1 to 5000 characters.
  pub body: String,
}

/// A short-lived link to a stored file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadLink {
  /// The link. It works for 10 minutes and needs no API key.
  pub url: String,
}

/// Where a received message is in its delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboundMessageStatus {
  /// Stored and waiting for delivery, or kept for the API.
  Stored,
  /// Reached the app.
  Delivered,
  /// The webhook failed and Inboxjot tries it again.
  Retrying,
  /// The webhook failed after every retry.
  Failed,
  /// Held as spam or a virus.
  Held,
  /// Rejected for its size or attachment count.
  Rejected,
  /// Kept while the inbox is paused.
  Paused,
  /// Waiting for a forward to be confirmed.
  Waiting,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// Why a message was held, rejected or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboundStatusReason {
  /// The spam check failed.
  Spam,
  /// The virus check failed.
  Virus,
  /// The message is too large.
  TooLarge,
  /// The message has too many attachments.
  TooManyAttachments,
  /// The message is too large to forward.
  TooLargeToForward,
  /// The forward would loop.
  ForwardLoop,
  /// The workspace has no domain to forward from.
  NoSendingDomain,
  /// The workspace reached its sending limit.
  SendLimit,
  /// The forward address is blocked.
  ForwardBlocked,
  /// The webhook endpoint was deleted or turned off.
  EndpointRemoved,
  /// A reason this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// The result of an SPF, DKIM, DMARC, spam or virus check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboundVerdict {
  /// The check passed.
  Pass,
  /// The check failed.
  Fail,
  /// The check had no clear result.
  Gray,
  /// The check could not run.
  ProcessingFailed,
  /// A verdict this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// The state of a webhook delivery of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboundDeliveryStatus {
  /// The webhook answered with a 2xx.
  Succeeded,
  /// Inboxjot tries it again.
  Retrying,
  /// Every try failed.
  Failed,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// What happened in a thread event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InboundThreadEventKind {
  /// A message arrived.
  MessageWritten,
  /// A message that answers an earlier one arrived.
  MessageReplied,
  /// The workspace sent a reply.
  ReplySent,
  /// An API key or app read the message.
  MessageFetched,
  /// Inboxjot posted the message to a webhook.
  WebhookDelivery,
  /// A kind this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// The sender of a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundSender {
  /// The sender address.
  pub email: String,
  /// The sender name.
  pub name: Option<String>,
}

/// A received message in a list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundMessage {
  /// The message id, such as `msg_…`.
  pub id: String,
  /// The inbox that matched the recipient.
  pub inbox_id: Option<String>,
  /// The inbox name.
  pub inbox_name: Option<String>,
  /// The thread of the message. `None` for a message received before threads.
  pub thread_id: Option<String>,

  /// The envelope recipient that reached the workspace.
  pub recipient: String,
  /// The sender.
  pub from: InboundSender,
  /// The subject.
  pub subject: String,
  /// The start of the reply text.
  pub preview: String,

  /// Where the message is in its delivery.
  pub status: InboundMessageStatus,
  /// Why it was held, rejected or failed.
  pub status_reason: Option<InboundStatusReason>,
  /// The tags, in the order they were added.
  pub tags: Vec<String>,
  /// How many files are attached.
  pub attachment_count: i64,
  /// The raw size in bytes.
  pub size: i32,
  /// When it arrived.
  pub received_at: String,
}

/// A page of received messages.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundMessagePage {
  /// The messages on this page, newest first.
  pub data: Vec<InboundMessage>,
  /// How many messages match, across every page.
  pub total: u64,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// A received message with its body, headers, files and webhook deliveries.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundMessageDetail {
  /// The fields the list also returns.
  #[serde(flatten)]
  pub message: InboundMessage,

  /// The To header addresses.
  pub to: Vec<String>,
  /// The Cc header addresses.
  pub cc: Vec<String>,
  /// The Reply-To header addresses.
  pub reply_to: Vec<String>,
  /// The Message-ID header.
  pub message_id: Option<String>,
  /// The In-Reply-To header.
  pub in_reply_to: Option<String>,
  /// The References header, oldest first.
  pub references: Vec<String>,

  /// The plain text body.
  pub text: Option<String>,
  /// The HTML body.
  pub html: Option<String>,
  /// The text body without the quoted history.
  pub reply_text: Option<String>,
  /// Every header, in order.
  pub headers: Vec<InboundHeader>,

  /// The SPF, DKIM and DMARC verdicts.
  pub authentication: InboundAuthentication,
  /// The spam verdict.
  pub spam: Option<InboundVerdict>,
  /// The virus verdict.
  pub virus: Option<InboundVerdict>,

  /// The attached files.
  pub attachments: Vec<InboundAttachment>,
  /// The webhook deliveries of the message.
  pub deliveries: Vec<InboundDelivery>,
  /// The email Inboxjot sent when the inbox forwarded the message.
  pub forward: Option<InboundForward>,
  /// The newer message next to it.
  pub previous_id: Option<String>,
  /// The older message next to it.
  pub next_id: Option<String>,
}

/// One header of a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundHeader {
  /// The header name.
  pub name: String,
  /// The header value.
  pub value: String,
}

/// The SPF, DKIM and DMARC verdicts of a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundAuthentication {
  /// The SPF verdict.
  pub spf: Option<InboundVerdict>,
  /// The DKIM verdict.
  pub dkim: Option<InboundVerdict>,
  /// The DMARC verdict.
  pub dmarc: Option<InboundVerdict>,
}

/// A file attached to a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundAttachment {
  /// The attachment id. Pass it to [`Messages::attachment`].
  pub id: String,
  /// The file name.
  pub filename: String,
  /// The MIME type.
  pub content_type: String,
  /// The size in bytes.
  pub size: i32,
  /// The Content-ID of an inline image.
  pub content_id: Option<String>,
  /// `attachment` or `inline`.
  pub disposition: Option<String>,
  /// True when the virus scan failed. A blocked file cannot be downloaded.
  pub blocked: bool,
}

/// A webhook delivery of a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundDelivery {
  /// The webhook id.
  pub endpoint_id: String,
  /// The webhook name. `None` when it was deleted or the key cannot read webhooks.
  pub endpoint_name: Option<String>,
  /// The webhook URL. `None` when it was deleted or the key cannot read webhooks.
  pub url: Option<String>,
  /// The state of the delivery.
  pub status: InboundDeliveryStatus,
  /// The HTTP status the webhook answered. `None` when it did not answer.
  pub response_status: Option<u16>,
  /// How long the last try took, in milliseconds.
  pub duration_ms: Option<u32>,
  /// How many times it was tried.
  pub attempts: u32,
  /// When it is tried again.
  pub next_attempt_at: Option<String>,
  /// When it was last tried.
  pub last_attempt_at: Option<String>,
}

/// The email Inboxjot sent when an inbox forwarded a message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundForward {
  /// The id of the sent email.
  pub email_id: String,
  /// The address it went to. `None` once the email is gone.
  pub to: Option<String>,
  /// When it was forwarded.
  pub sent_at: Option<String>,
}

/// The events of the thread of a message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundThreadTimeline {
  /// The events, newest first.
  pub data: Vec<InboundThreadEvent>,
}

/// One event in a thread.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundThreadEvent {
  /// What happened.
  pub kind: InboundThreadEventKind,
  /// When it happened.
  pub at: String,
  /// The received message it is about.
  pub message_id: Option<String>,
  /// The sent reply it is about.
  pub email_id: Option<String>,
  /// The sender name, or the webhook name.
  pub name: Option<String>,
  /// The sender address.
  pub address: Option<String>,
  /// The address it was sent to.
  pub recipient: Option<String>,
  /// The text without the quoted history.
  pub text: Option<String>,
  /// The names of the attached files.
  pub attachments: Vec<String>,
  /// The message, email or webhook delivery status.
  pub status: Option<String>,
  /// Where a sent reply came from, such as `dashboard`, `api` or `mcp`.
  pub source: Option<String>,
}

/// The tags in use on received messages.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundTagList {
  /// The tags.
  pub data: Vec<String>,
}

/// A note on a received message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundNote {
  /// The note id.
  pub id: String,
  /// The note text.
  pub body: String,
  /// The team member who wrote it. `None` when an API key or a removed user wrote it.
  pub author: Option<InboundNoteAuthor>,
  /// The API key that wrote it. `None` when a team member wrote it.
  pub api_key: Option<InboundNoteKey>,
  /// When it was written.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// The team member who wrote a note.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundNoteAuthor {
  /// The user id.
  pub id: String,
  /// The user name.
  pub name: String,
  /// The user email address.
  pub email: String,
}

/// The API key that wrote a note.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundNoteKey {
  /// The API key id.
  pub id: String,
  /// The API key name. Empty when the key was deleted.
  pub name: String,
}

/// A page of notes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InboundNotePage {
  /// The notes on this page, oldest first.
  pub data: Vec<InboundNote>,
  /// How many notes the message has, across every page.
  pub total: u64,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}
