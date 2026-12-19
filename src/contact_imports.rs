use std::collections::BTreeMap;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;

/// Imports of contacts from a CSV file. Get it with [`Inboxjot::contact_imports`].
///
/// An import runs three steps. Call [`ContactImports::create_upload_url`] for a
/// signed URL, `PUT` the file to it, then call [`ContactImports::create`] with the
/// key.
#[derive(Clone, Debug)]
pub struct ContactImports<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> ContactImports<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Lists the 20 latest imports of the workspace, newest first.
  pub async fn list(&self) -> Result<Vec<ContactImport>> {
    let path = ["v1", "contact-imports"];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Creates a signed URL to upload one CSV file to. `PUT` the file to
  /// [`ImportUploadTarget::upload_url`] with the same `Content-Type` and size, then
  /// call [`ContactImports::create`] with the key.
  pub async fn create_upload_url(
    &self,
    upload: &CreateImportUploadUrl,
  ) -> Result<ImportUploadTarget> {
    let path = ["v1", "contact-imports", "presign"];
    self.client.send(Method::POST, &path, Some(upload), self.key()).await
  }

  /// Queues the import of an uploaded file. Call [`ContactImports::get`] to follow
  /// its progress.
  pub async fn create(&self, import: &CreateContactImport) -> Result<ContactImport> {
    let path = ["v1", "contact-imports"];
    self.client.send(Method::POST, &path, Some(import), self.key()).await
  }

  /// Gets an import and its progress.
  pub async fn get(&self, import_id: &str) -> Result<ContactImport> {
    let path = ["v1", "contact-imports", import_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The file of [`ContactImports::create_upload_url`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateImportUploadUrl {
  /// The content type of the file: `text/csv` or `application/vnd.ms-excel`.
  pub content_type: String,
  /// The file size in bytes, up to 100 MB.
  pub size: u64,
}

/// Where to upload one CSV file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ImportUploadTarget {
  /// The signed URL to `PUT` the file to. It works for 5 minutes.
  pub upload_url: String,
  /// The key to send as `file_key` to [`ContactImports::create`].
  pub key: String,
}

/// The uploaded file of [`ContactImports::create`] and how to read it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateContactImport {
  /// The `key` from [`ContactImports::create_upload_url`].
  pub file_key: String,
  /// The name of the file, 1 to 255 characters.
  pub file_name: String,
  /// How many rows the file has, without the header row.
  pub total_rows: i32,
  /// Each column name and the contact field it fills: `email`, `first_name`,
  /// `last_name` or a property key. `None` skips the column. One column must fill
  /// `email`.
  pub mapping: BTreeMap<String, Option<String>>,

  /// A static segment, by id or alias. The import adds each contact to it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub segment_id: Option<String>,
  /// A topic, by id or alias. The import subscribes each contact to it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub topic_id: Option<String>,
  /// Set to `true` to confirm that the contacts agreed to get the topic. Needed with
  /// `topic_id`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub topic_consent: Option<bool>,
}

/// An import of contacts and its progress.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactImport {
  /// The import id.
  pub id: String,
  /// The workspace id.
  pub workspace_id: String,
  /// The id of the user who started the import.
  pub creator_id: String,

  /// The name of the uploaded file.
  pub file_name: String,
  /// The key of the uploaded file. `None` after the file is deleted.
  pub file_key: Option<String>,
  /// Each column of the file and the contact field it fills. `None` skips the
  /// column.
  pub mapping: BTreeMap<String, Option<String>>,
  /// The static segment that gets the contacts.
  pub segment_id: Option<String>,
  /// The topic that the contacts subscribe to.
  pub topic_id: Option<String>,

  /// `queued`, `importing`, `completed` or `failed`.
  pub status: String,
  /// How many rows the file has.
  pub total_rows: i32,
  /// How many rows the import has read.
  pub processed_rows: i32,
  /// How many contacts the import created.
  pub created_count: i32,
  /// How many contacts the import changed.
  pub updated_count: i32,
  /// How many rows the import skipped.
  pub skipped_count: i32,
  /// The rows that the import skipped, and why.
  pub errors: Vec<ContactImportError>,

  /// When the import finished. `None` until then.
  pub completed_at: Option<String>,
  /// When the import started.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// A row that an import skipped.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContactImportError {
  /// The row number in the file.
  pub row: u64,
  /// The email address in the row. Empty when the row has no valid address.
  pub email: String,
  /// Why the row was skipped.
  pub reason: String,
}
