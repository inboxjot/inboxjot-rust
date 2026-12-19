use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::{SortDirection, StatusOk};

/// The addresses that get no email. Get it with [`Inboxjot::suppressions`].
#[derive(Clone, Debug)]
pub struct Suppressions<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Suppressions<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the suppressed addresses of the workspace.
  pub async fn list(&self, params: &ListSuppressions) -> Result<SuppressionPage> {
    let path = ["v1", "suppressions"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Adds addresses as manual suppressions.
  pub async fn create(
    &self,
    suppressions: &CreateSuppressions,
  ) -> Result<AddedSuppressions> {
    let path = ["v1", "suppressions"];
    self
      .client
      .send(Method::POST, &path, Some(suppressions), self.key())
      .await
  }

  /// Removes a suppression, so email to the address sends again. A complaint cannot
  /// be removed: only the recipient can lift it.
  pub async fn delete(&self, suppression_id: &str) -> Result<StatusOk> {
    let path = ["v1", "suppressions", suppression_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filters and the page of [`Suppressions::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListSuppressions {
  /// Keeps the suppressions with this reason.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reason: Option<SuppressionReason>,
  /// Text to find in the email address.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,

  /// `added` or `email`. The API default is `added`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sort: Option<String>,
  /// The sort direction. The API default is `desc`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many suppressions to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The addresses of [`Suppressions::create`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateSuppressions {
  /// The email addresses to suppress, 1 to 1,000.
  pub emails: Vec<String>,
}

/// Why an address is suppressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SuppressionReason {
  /// An email to the address bounced.
  Bounce,
  /// The recipient marked an email as spam.
  Complaint,
  /// A person or an API call added it.
  Manual,
  /// A reason this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// Which email a suppression stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SuppressionScope {
  /// Every email.
  All,
  /// Campaigns and automations only.
  Marketing,
  /// A scope this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// Where a suppression came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SuppressionSource {
  /// A person added it.
  User,
  /// An email sent from the API caused it.
  Api,
  /// An email sent from the dashboard caused it.
  Dashboard,
  /// A source this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// A suppressed address.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Suppression {
  /// The suppression id.
  pub id: String,
  /// The suppressed email address.
  pub email: String,
  /// Why the address is suppressed.
  pub reason: SuppressionReason,
  /// Which email the suppression stops.
  pub scope: SuppressionScope,
  /// The message from the receiving server for a bounce or a complaint.
  pub details: Option<String>,

  /// Where the suppression came from.
  pub source: Option<SuppressionSource>,
  /// The name of the person who added it.
  pub creator_name: Option<String>,
  /// The id of the email that caused it.
  pub source_email_id: Option<String>,

  /// When the suppression ends. `None` when it does not end.
  pub expires_at: Option<String>,
  /// When it was added.
  pub created_at: String,
}

/// A page of suppressed addresses.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuppressionPage {
  /// The suppressions on this page.
  pub data: Vec<Suppression>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// The result of [`Suppressions::create`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AddedSuppressions {
  /// How many addresses were added.
  pub added: u64,
  /// How many addresses were on the list already.
  pub skipped: u64,
}
