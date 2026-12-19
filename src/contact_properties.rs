use reqwest::Method;
use serde::Deserialize;

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;

/// The custom fields of contacts. Get it with [`Inboxjot::contact_properties`].
#[derive(Clone, Debug)]
pub struct ContactProperties<'a> {
  client: &'a Inboxjot,
}

impl<'a> ContactProperties<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client }
  }

  /// Lists the contact properties of the workspace.
  pub async fn list(&self) -> Result<Vec<ContactProperty>> {
    let path = ["v1", "contact-properties"];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }
}

/// A custom field of contacts.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactProperty {
  /// The property id.
  pub id: String,
  /// The workspace id.
  pub workspace_id: String,
  /// The key in a contact's `properties`, such as `plan`.
  pub key: String,
  /// The name shown in the dashboard.
  pub label: String,
  /// The type of the values.
  #[serde(rename = "type")]
  pub kind: ContactPropertyType,
  /// The choices of a `Choice` property. `None` for other types.
  pub options: Option<Vec<String>>,
  /// When it was created.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// The type of the values of a contact property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ContactPropertyType {
  /// Text.
  Text,
  /// A number.
  Number,
  /// `true` or `false`.
  Boolean,
  /// A date.
  Date,
  /// One of the `options` of the property.
  Choice,
  /// A type this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}
