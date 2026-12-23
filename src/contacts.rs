use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::{SortDirection, StatusOk};

#[derive(Clone, Debug)]
pub struct Contacts<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Contacts<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  pub async fn create(&self, contact: &CreateContact) -> Result<SavedContact> {
    let path = ["v1", "contacts"];
    self.client.send(Method::POST, &path, Some(contact), self.key()).await
  }

  pub async fn list(&self, params: &ListContacts) -> Result<ContactListPage> {
    let path = ["v1", "contacts"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  pub async fn get(&self, contact_id_or_email: &str) -> Result<Contact> {
    let path = ["v1", "contacts", contact_id_or_email];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  pub async fn update(
    &self,
    contact_id_or_email: &str,
    contact: &UpdateContact,
  ) -> Result<Contact> {
    let path = ["v1", "contacts", contact_id_or_email];
    self
      .client
      .send(Method::PATCH, &path, Some(contact), self.key())
      .await
  }

  pub async fn delete(&self, contact_id_or_email: &str) -> Result<StatusOk> {
    let path = ["v1", "contacts", contact_id_or_email];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  /// Lists the events of a contact, newest first.
  pub async fn list_events(
    &self,
    contact_id_or_email: &str,
    params: &ListContactEvents,
  ) -> Result<ContactEventPage> {
    let path = ["v1", "contacts", contact_id_or_email, "events"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  pub async fn erase(&self, erasure: &EraseContact) -> Result<QueuedErasure> {
    let path = ["v1", "contacts", "erase"];
    self.client.send(Method::POST, &path, Some(erasure), self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateContact {
  pub email: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub user_id: Option<String>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub first_name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub last_name: Option<String>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
  /// A time zone name, such as `America/New_York`. Automations and campaigns use it to
  /// send at the local time of the contact.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub timezone: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub properties: Option<Map<String, Value>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub subscribed: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub segment_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[allow(clippy::option_option)]
pub struct UpdateContact {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub user_id: Option<Option<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub first_name: Option<Option<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub last_name: Option<Option<String>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
  /// A time zone name, such as `America/New_York`. Automations and campaigns use it to
  /// send at the local time of the contact.
  /// `Some(None)` clears it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub timezone: Option<Option<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<Option<String>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub properties: Option<Map<String, Value>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub subscribed: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub segment_ids: Option<Vec<String>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub topics: Option<Vec<TopicChoice>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub brands: Option<Vec<BrandChoice>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TopicChoice {
  pub id: String,
  pub status: TopicStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicStatus {
  Subscribed,
  Unsubscribed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BrandChoice {
  pub id: String,
  pub status: BrandStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BrandStatus {
  Subscribed,
  Unsubscribed,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SavedContact {
  pub id: String,
  pub email: String,
  #[serde(default)]
  pub user_id: Option<String>,
  pub first_name: Option<String>,
  pub last_name: Option<String>,

  pub status: ContactStatus,
  pub language: String,
  /// The time zone name, such as `America/New_York`.
  pub timezone: Option<String>,
  pub properties: Map<String, Value>,

  pub segments: Vec<SegmentRef>,
  pub topics: Vec<ContactTopic>,
  #[serde(default)]
  pub brands: Vec<ContactBrand>,

  pub created_at: String,
  pub updated_at: String,
  pub created: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Contact {
  pub id: String,
  pub email: String,
  #[serde(default)]
  pub user_id: Option<String>,
  pub first_name: Option<String>,
  pub last_name: Option<String>,

  pub status: ContactStatus,
  pub language: String,
  /// The time zone name, such as `America/New_York`.
  pub timezone: Option<String>,
  pub properties: Map<String, Value>,

  pub segments: Vec<SegmentRef>,
  pub topics: Vec<ContactTopic>,
  #[serde(default)]
  pub brands: Vec<ContactBrand>,

  pub created_at: String,
  pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SegmentRef {
  pub id: String,
  pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactTopic {
  pub id: String,
  pub name: String,
  pub status: Option<ContactStatus>,
  pub subscribed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactBrand {
  pub id: String,
  pub name: String,
  pub status: ContactStatus,
  pub paused_until: Option<String>,
  pub unsubscribed_at: Option<String>,
  pub unsubscribe_source: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ContactStatus {
  Subscribed,
  Pending,
  NotSubscribed,
  Unsubscribed,
  #[serde(other)]
  Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct EraseContact {
  pub email: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ErasureStatus {
  Queued,
  #[serde(other)]
  Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct QueuedErasure {
  pub status: ErasureStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListContacts {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sort: Option<ContactSort>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<ContactStatus>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub segment_id: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactSort {
  Added,
  Contact,
  LastActivity,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactListPage {
  pub data: Vec<ContactListItem>,
  pub total: u64,
  pub next_cursor: Option<String>,
  pub prev_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactListItem {
  pub id: String,
  pub email: String,
  pub first_name: Option<String>,
  pub last_name: Option<String>,

  pub status: ContactStatus,
  pub is_suppressed: bool,
  pub properties: Map<String, Value>,

  pub segments: Vec<SegmentRef>,
  pub last_activity: Option<LastActivity>,
  pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LastActivity {
  #[serde(rename = "type")]
  pub kind: String,
  pub at: String,
}

/// The filter and the page of [`Contacts::list_events`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListContactEvents {
  /// Keeps only events with this name.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub event: Option<String>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many events to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// An event of a contact.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactEvent {
  /// The event id.
  pub id: String,
  /// The event name.
  pub event: String,
  /// The event properties.
  pub properties: Map<String, Value>,
  /// `api` for an event from your server, `client` for one from a browser with a
  /// tracking key, `automation` for one a track event step recorded.
  pub source: String,
  /// When the event happened.
  pub occurred_at: String,
}

/// A page of contact events.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactEventPage {
  /// The events on this page, newest first.
  pub data: Vec<ContactEvent>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}
