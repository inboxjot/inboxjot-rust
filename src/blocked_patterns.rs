use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::{SortDirection, StatusOk};

/// The address patterns that get no email. Get it with [`Inboxjot::blocked_patterns`].
#[derive(Clone, Debug)]
pub struct BlockedPatterns<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> BlockedPatterns<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the blocked patterns of the workspace.
  pub async fn list(&self, params: &ListBlockedPatterns) -> Result<BlockedPatternPage> {
    let path = ["v1", "blocked-patterns"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Blocks every address that matches a pattern. A workspace has up to 100 patterns.
  pub async fn create(&self, pattern: &CreateBlockedPattern) -> Result<BlockedPattern> {
    let path = ["v1", "blocked-patterns"];
    self.client.send(Method::POST, &path, Some(pattern), self.key()).await
  }

  /// Changes the description. To change the pattern, delete it and create another.
  pub async fn update(
    &self,
    blocked_pattern_id: &str,
    pattern: &UpdateBlockedPattern,
  ) -> Result<BlockedPattern> {
    let path = ["v1", "blocked-patterns", blocked_pattern_id];
    self
      .client
      .send(Method::PATCH, &path, Some(pattern), self.key())
      .await
  }

  /// Removes a pattern, so email to the addresses that match it sends again.
  pub async fn delete(&self, blocked_pattern_id: &str) -> Result<StatusOk> {
    let path = ["v1", "blocked-patterns", blocked_pattern_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filters and the page of [`BlockedPatterns::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListBlockedPatterns {
  /// Text to find in the pattern or its description.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,

  /// The sort column. The API default is `created`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sort: Option<BlockedPatternSort>,
  /// The sort direction. The API default is `desc`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many patterns to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The sort column of [`BlockedPatterns::list`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BlockedPatternSort {
  /// When the pattern was added.
  Created,
  /// When the pattern was last changed.
  Updated,
  /// The pattern text.
  Pattern,
}

/// The pattern of [`BlockedPatterns::create`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateBlockedPattern {
  /// An email address with 1 to 5 wildcards, such as `*@example.com`. `*` stands for
  /// any characters, or none.
  pub pattern: String,
  /// What the pattern is for, up to 100 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
}

/// The change of [`BlockedPatterns::update`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[allow(clippy::option_option)]
pub struct UpdateBlockedPattern {
  /// What the pattern is for, up to 100 characters. `Some(None)` clears it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub description: Option<Option<String>>,
}

/// A pattern of addresses that get no email.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BlockedPattern {
  /// The blocked pattern id.
  pub id: String,
  /// The pattern in lowercase.
  pub pattern: String,
  /// What the pattern is for.
  pub description: Option<String>,
  /// The name of the person who added it.
  pub creator_name: Option<String>,

  /// When it was added.
  pub created_at: String,
  /// When it was last changed.
  pub updated_at: String,
}

/// A page of blocked patterns.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BlockedPatternPage {
  /// The patterns on this page.
  pub data: Vec<BlockedPattern>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}
