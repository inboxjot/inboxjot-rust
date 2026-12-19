use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::emails::EmailStatus;
use crate::error::Result;
use crate::shared::StatusOk;

/// The API keys of the workspace. Get it with [`Inboxjot::api_keys`].
///
/// Only a `Full` API key can create, roll or delete an API key.
#[derive(Clone, Debug)]
pub struct ApiKeys<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> ApiKeys<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header of [`ApiKeys::delete`].
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the API keys of the workspace.
  pub async fn list(&self, params: &ListApiKeys) -> Result<ApiKeyPage> {
    let path = ["v1", "api-keys"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Creates an API key. Only this response holds the secret part of the key.
  ///
  /// This call sends no `Idempotency-Key` header, because the response holds a
  /// secret.
  pub async fn create(&self, key: &CreateApiKey) -> Result<CreatedApiKey> {
    let path = ["v1", "api-keys"];
    self.client.send(Method::POST, &path, Some(key), None).await
  }

  /// Gets an API key with its use in the last 30 days.
  pub async fn get(&self, key_id: &str) -> Result<ApiKeyDetail> {
    let path = ["v1", "api-keys", key_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Replaces the secret of an API key. Only this response holds the new secret
  /// part of the key.
  ///
  /// This call sends no `Idempotency-Key` header, because the response holds a
  /// secret.
  pub async fn roll(&self, key_id: &str, roll: &RollApiKey) -> Result<RolledApiKey> {
    let path = ["v1", "api-keys", key_id, "roll"];
    self.client.send(Method::POST, &path, Some(roll), None).await
  }

  /// Deletes an API key. Requests with it fail at once.
  pub async fn delete(&self, key_id: &str) -> Result<StatusOk> {
    let path = ["v1", "api-keys", key_id];
    self
      .client
      .send(Method::DELETE, &path, NO_BODY, self.idempotency_key.as_deref())
      .await
  }
}

/// The API key that [`ApiKeys::create`] creates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateApiKey {
  /// The key name, 1 to 100 characters.
  pub name: String,
  /// What the key can do. The API default is `Full`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub permission: Option<ApiKeyPermission>,
  /// What a `Custom` key can do. A write scope includes the read scope of the
  /// same resource. A custom key needs at least one scope.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub scopes: Option<Vec<ApiKeyScope>>,
  /// The events a `Tracking` key can send, up to 50. An empty list allows any
  /// event.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub allowed_events: Option<Vec<String>>,
  /// A domain to limit the key to. The key can then send only from this domain.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub domain_id: Option<String>,
  /// When the key stops working: `never`, `30d`, `90d` or `1y`. The API default
  /// is `never`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub expires_in: Option<String>,
  /// The IP addresses that can use the key, up to 50. An empty list lets every
  /// address use it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ip_allowlist: Option<Vec<String>>,
}

/// The options of [`ApiKeys::roll`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RollApiKey {
  /// When the old key stops working: `now`, `1h` or `24h`. The API default is
  /// `now`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub old_key_expires_in: Option<String>,
}

/// The filter and the page of [`ApiKeys::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListApiKeys {
  /// Text to find in the key name, up to 200 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,

  /// A `next_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  /// A `prev_cursor` from the last page.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  /// How many keys to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// Whether an API key works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApiKeyStatus {
  /// The key works.
  Active,
  /// The key does not work.
  Inactive,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// What an API key can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApiKeyPermission {
  /// Every API call.
  Full,
  /// Only sending email.
  Sending,
  /// Only tracking events.
  Tracking,
  /// Only what the `scopes` of the key allow.
  Custom,
  /// A permission this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// One thing a `Custom` API key can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ApiKeyScope {
  /// `emails:read`.
  #[serde(rename = "emails:read")]
  EmailsRead,
  /// `emails:write`.
  #[serde(rename = "emails:write")]
  EmailsWrite,
  /// `inbound:read`.
  #[serde(rename = "inbound:read")]
  InboundRead,
  /// `inbound:write`.
  #[serde(rename = "inbound:write")]
  InboundWrite,
  /// `contacts:read`.
  #[serde(rename = "contacts:read")]
  ContactsRead,
  /// `contacts:write`.
  #[serde(rename = "contacts:write")]
  ContactsWrite,
  /// `campaigns:read`.
  #[serde(rename = "campaigns:read")]
  CampaignsRead,
  /// `campaigns:write`.
  #[serde(rename = "campaigns:write")]
  CampaignsWrite,
  /// `automations:read`.
  #[serde(rename = "automations:read")]
  AutomationsRead,
  /// `automations:write`.
  #[serde(rename = "automations:write")]
  AutomationsWrite,
  /// `templates:read`.
  #[serde(rename = "templates:read")]
  TemplatesRead,
  /// `templates:write`.
  #[serde(rename = "templates:write")]
  TemplatesWrite,
  /// `domains:read`.
  #[serde(rename = "domains:read")]
  DomainsRead,
  /// `domains:write`.
  #[serde(rename = "domains:write")]
  DomainsWrite,
  /// `webhooks:read`.
  #[serde(rename = "webhooks:read")]
  WebhooksRead,
  /// `webhooks:write`.
  #[serde(rename = "webhooks:write")]
  WebhooksWrite,
  /// `settings:read`.
  #[serde(rename = "settings:read")]
  SettingsRead,
  /// `settings:write`.
  #[serde(rename = "settings:write")]
  SettingsWrite,
  /// `api_keys:read`.
  #[serde(rename = "api_keys:read")]
  ApiKeysRead,
  /// `api_keys:write`.
  #[serde(rename = "api_keys:write")]
  ApiKeysWrite,
  /// A scope this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// An API key in a list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiKeyListItem {
  /// The key id.
  pub id: String,
  /// The key name.
  pub name: String,
  /// The first part of the key, `ibx`.
  pub prefix: String,
  /// The second part of the key. It identifies the key and is not secret.
  pub short_token: String,

  /// Whether the key works.
  pub status: ApiKeyStatus,
  /// What the key can do.
  pub permission: ApiKeyPermission,
  /// What a `Custom` key can do. Empty for every other key.
  pub scopes: Vec<ApiKeyScope>,
  /// The domain the key is limited to.
  pub domain_id: Option<String>,
  /// The name of the domain the key is limited to.
  pub domain_name: Option<String>,

  /// When the key stops working.
  pub expires_at: Option<String>,
  /// When the key was last used.
  pub last_used_at: Option<String>,
  /// When the key was created.
  pub created_at: String,
}

/// A page of API keys.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiKeyPage {
  /// The keys on this page.
  pub data: Vec<ApiKeyListItem>,
  /// How many keys match, across every page.
  pub total: u64,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// An API key with its use in the last 30 days.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiKeyDetail {
  /// The key id.
  pub id: String,
  /// The key name.
  pub name: String,
  /// The first part of the key, `ibx`.
  pub prefix: String,
  /// The second part of the key. It identifies the key and is not secret.
  pub short_token: String,
  /// The name of the user who created the key.
  pub creator_name: Option<String>,

  /// Whether the key works.
  pub status: ApiKeyStatus,
  /// What the key can do.
  pub permission: ApiKeyPermission,
  /// What a `Custom` key can do. Empty for every other key.
  pub scopes: Vec<ApiKeyScope>,
  /// The domain the key is limited to.
  pub domain_id: Option<String>,
  /// The name of the domain the key is limited to.
  pub domain_name: Option<String>,
  /// The IP addresses that can use the key. An empty list lets every address use it.
  pub ip_allowlist: Vec<String>,
  /// The events a `Tracking` key can send. An empty list allows any event.
  pub allowed_events: Vec<String>,
  /// How many requests per second the key can make.
  pub requests_per_second: i32,

  /// When the key stops working.
  pub expires_at: Option<String>,
  /// The short token of the old key while it still works after a roll.
  pub previous_short_token: Option<String>,
  /// When the old key stops working after a roll.
  pub previous_expires_at: Option<String>,

  /// Emails sent with the key in the last 30 days.
  pub sent_last_30_days: i32,
  /// Emails sent with the key and delivered in the last 30 days.
  pub delivered_last_30_days: i32,
  /// Emails sent with the key that bounced in the last 30 days.
  pub bounced_last_30_days: i32,
  /// Requests made with the key in the last 30 days.
  pub requests_last_30_days: u64,
  /// Requests made with the key that failed in the last 30 days.
  pub errors_last_30_days: u64,

  /// The latest emails sent with the key.
  pub recent_emails: Vec<ApiKeyRecentEmail>,
  /// The latest requests made with the key.
  pub recent_requests: Vec<ApiKeyRecentRequest>,

  /// When the key was last used.
  pub last_used_at: Option<String>,
  /// When the key was created.
  pub created_at: String,
}

/// A new API key, with its secret.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreatedApiKey {
  /// The key id.
  pub id: String,
  /// The workspace the key belongs to.
  pub workspace_id: String,
  /// The user who created the key.
  pub creator_id: String,
  /// The key name.
  pub name: String,
  /// The first part of the key, `ibx`.
  pub prefix: String,
  /// The second part of the key. It identifies the key and is not secret.
  pub short_token: String,
  /// The secret part of the key. Only this response holds it, so store it now.
  /// The full key is `prefix_short_token_long_token`.
  pub long_token: String,
  /// The secret your server signs user tokens with, for a `Tracking` key. Only
  /// this response holds it, so store it now.
  pub signing_secret: Option<String>,

  /// Whether the key works.
  pub status: ApiKeyStatus,
  /// What the key can do.
  pub permission: ApiKeyPermission,
  /// What a `Custom` key can do. Empty for every other key.
  pub scopes: Vec<ApiKeyScope>,
  /// The domain the key is limited to.
  pub domain_id: Option<String>,
  /// The IP addresses that can use the key. An empty list lets every address use it.
  pub ip_allowlist: Vec<String>,
  /// The events a `Tracking` key can send. An empty list allows any event.
  pub allowed_events: Vec<String>,

  /// When the key stops working.
  pub expires_at: Option<String>,
  /// The short token of the key before a roll. `None` for a new key.
  pub previous_short_token: Option<String>,
  /// A hash of the secret part of the key before a roll. `None` for a new key.
  pub previous_long_token: Option<String>,
  /// When the key before a roll stops working. `None` for a new key.
  pub previous_expires_at: Option<String>,

  /// When the key was last used.
  pub last_used_at: Option<String>,
  /// When the key was created.
  pub created_at: String,
  /// When the key last changed.
  pub updated_at: String,
}

/// An API key after a roll, with its new secret.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RolledApiKey {
  /// The key id. It does not change.
  pub id: String,
  /// The key name.
  pub name: String,
  /// The first part of the key, `ibx`.
  pub prefix: String,
  /// The new second part of the key.
  pub short_token: String,
  /// The new secret part of the key. Only this response holds it, so store it
  /// now.
  pub long_token: String,
  /// The secret your server signs user tokens with, for a `Tracking` key. Only
  /// this response holds it, so store it now.
  pub signing_secret: Option<String>,
  /// When the old key stops working. `None` when it stopped at once.
  pub previous_expires_at: Option<String>,
}

/// An email sent with an API key.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiKeyRecentEmail {
  /// The email id.
  pub id: String,
  /// The recipients.
  pub to: Vec<String>,
  /// The subject.
  pub subject: String,
  /// The latest status of the email.
  pub status: EmailStatus,
  /// When the email was sent.
  pub created_at: String,
}

/// A request made with an API key.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApiKeyRecentRequest {
  /// The request id.
  pub request_id: String,
  /// The HTTP method.
  pub method: String,
  /// The request path.
  pub path: String,
  /// The HTTP status of the answer.
  pub status: i32,
  /// How long the request took, in milliseconds.
  pub duration_ms: i32,
  /// The address the request came from.
  pub ip_address: String,
  /// When the request was made.
  pub occurred_at: String,
}
