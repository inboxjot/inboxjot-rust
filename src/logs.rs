use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::SortDirection;

/// The API requests of the workspace. Get it with [`Inboxjot::logs`].
#[derive(Clone, Debug)]
pub struct Logs<'a> {
  client: &'a Inboxjot,
}

impl<'a> Logs<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client }
  }

  /// Lists the API requests of the workspace, newest first.
  pub async fn list(&self, params: &ListLogs) -> Result<LogPage> {
    let path = ["v1", "logs"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Gets an API request with its request and response bodies.
  pub async fn get(&self, request_id: &str) -> Result<LogDetail> {
    let path = ["v1", "logs", request_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }
}

/// The filters and the page of [`Logs::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListLogs {
  /// `Succeeded` keeps requests with a status below 400. `Failed` keeps the others.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub outcome: Option<LogOutcome>,
  /// Keeps the requests of one API key or connected app, by its id.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub api_key_id: Option<String>,
  /// A request id, or text to find in the method and the path.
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
  /// How many requests to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The outcome that [`Logs::list`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LogOutcome {
  /// Requests with a status below 400.
  Succeeded,
  /// Requests with a status of 400 or more.
  Failed,
}

/// Who made an API request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LogCallerKind {
  /// An API key.
  Key,
  /// A connected app.
  App,
  /// A caller this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// An API request in a list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Log {
  /// The request id.
  pub request_id: String,
  /// The HTTP method.
  pub method: String,
  /// The request path.
  pub path: String,
  /// The HTTP status of the response.
  pub status: i32,
  /// A short summary of what the request did. Empty when the caller cannot read the
  /// resource.
  pub summary: String,
  /// How long the API took to answer, in milliseconds.
  pub duration_ms: i32,
  /// The error name of a failed request, such as `validation_error`. Empty when it
  /// succeeded.
  pub error_name: String,
  /// The error message of a failed request. Empty when it succeeded.
  pub error_message: String,

  /// The id of the API key or connected app that made the request.
  pub api_key_id: String,
  /// The name of the API key or connected app that made the request. `None` when it
  /// no longer exists.
  pub api_key_name: Option<String>,
  /// Whether an API key or a connected app made the request. `None` when it no
  /// longer exists.
  pub caller_kind: Option<LogCallerKind>,

  /// When the request arrived.
  pub occurred_at: String,
}

/// A page of API requests.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LogPage {
  /// The API requests on this page.
  pub data: Vec<Log>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// An API request with its request and response bodies.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LogDetail {
  /// The request id.
  pub request_id: String,
  /// The HTTP method.
  pub method: String,
  /// The request path.
  pub path: String,
  /// The HTTP status of the response.
  pub status: i32,
  /// A short summary of what the request did. Empty when the caller cannot read the
  /// resource.
  pub summary: String,
  /// How long the request took, in milliseconds.
  pub duration_ms: i32,
  /// The id of the resource that the request read or changed. Empty when there is
  /// none.
  pub resource_id: String,
  /// The IP address of the caller.
  pub ip_address: String,

  /// The request body as text. Empty after the content retention of the plan, or
  /// when the caller cannot read the resource.
  pub request_body: String,
  /// The response body as text. Empty after the content retention of the plan, or
  /// when the caller cannot read the resource.
  pub response_body: String,
  /// The size of the response body, in bytes.
  pub response_size: i32,

  /// The id of the API key or connected app that made the request.
  pub api_key_id: String,
  /// The name of the API key or connected app that made the request. `None` when it
  /// no longer exists.
  pub api_key_name: Option<String>,
  /// Whether an API key or a connected app made the request. `None` when it no
  /// longer exists.
  pub caller_kind: Option<LogCallerKind>,

  /// When the request arrived.
  pub occurred_at: String,
}
