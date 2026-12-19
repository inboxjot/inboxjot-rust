use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::{Error, Result};
use crate::shared::{SortDirection, StatusOk};

#[derive(Clone, Debug)]
pub struct Images<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
}

impl<'a> Images<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None }
  }

  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  pub async fn list(&self, params: &ListImages) -> Result<ImagePage> {
    let path = ["v1", "images"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  pub async fn upload(&self, image: &UploadImage) -> Result<Image> {
    if self.idempotency_key.is_some() {
      return Err(Error::UnsupportedIdempotencyKey);
    }
    let content_type = get_image_content_type(&image.file)?;

    let upload = CreateUploadUrl { content_type, size: image.file.len() as u64 };
    let target = self.create_upload_url(&upload).await?;

    self
      .client
      .put_upload(&target.upload_url, image.file.clone(), content_type.as_str())
      .await?;

    let added = AddImage {
      key: target.key,
      file_name: image.file_name.clone(),
    };
    self.add(&added).await
  }

  /// Creates a signed URL to upload one image to. `PUT` the file to
  /// [`ImageUploadTarget::upload_url`] with the same `Content-Type`, then call
  /// [`Images::add`] with the key.
  ///
  /// [`Images::upload`] runs the three steps in one call.
  pub async fn create_upload_url(
    &self,
    upload: &CreateUploadUrl,
  ) -> Result<ImageUploadTarget> {
    let path = ["v1", "images", "presign"];
    self.client.send(Method::POST, &path, Some(upload), self.key()).await
  }

  /// Adds an uploaded file to the image library. Send the key from
  /// [`Images::create_upload_url`] after the upload is done.
  pub async fn add(&self, image: &AddImage) -> Result<Image> {
    let path = ["v1", "images"];
    self.client.send(Method::POST, &path, Some(image), self.key()).await
  }

  pub async fn get(&self, image_id: &str) -> Result<Image> {
    let path = ["v1", "images", image_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  pub async fn delete(&self, image_id: &str) -> Result<StatusOk> {
    let path = ["v1", "images", image_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

fn get_image_content_type(bytes: &[u8]) -> Result<ImageContentType> {
  if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
    Ok(ImageContentType::Png)
  } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
    Ok(ImageContentType::Jpeg)
  } else if bytes.starts_with(&[0x47, 0x49, 0x46, 0x38]) {
    Ok(ImageContentType::Gif)
  } else {
    Err(Error::UnsupportedImage)
  }
}

/// The file of [`Images::create_upload_url`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CreateUploadUrl {
  /// The content type of the file.
  pub content_type: ImageContentType,
  /// The file size in bytes, up to 5 MB.
  pub size: u64,
}

/// The content type of an image file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum ImageContentType {
  /// `image/png`.
  #[serde(rename = "image/png")]
  Png,
  /// `image/jpeg`.
  #[serde(rename = "image/jpeg")]
  Jpeg,
  /// `image/gif`.
  #[serde(rename = "image/gif")]
  Gif,
}

impl ImageContentType {
  /// The value of the `Content-Type` header, such as `image/png`.
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Png => "image/png",
      Self::Jpeg => "image/jpeg",
      Self::Gif => "image/gif",
    }
  }
}

/// Where to upload one image.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ImageUploadTarget {
  /// The signed URL to `PUT` the file to.
  pub upload_url: String,
  /// The key to send to [`Images::add`].
  pub key: String,
}

/// The uploaded file of [`Images::add`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AddImage {
  /// The `key` from [`Images::create_upload_url`].
  pub key: String,
  /// The file name, up to 255 characters. The API default is `image`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub file_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadImage {
  pub file: Vec<u8>,
  pub file_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListImages {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
  pub kind: Option<ImageType>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub direction: Option<SortDirection>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub before: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageType {
  Png,
  Jpeg,
  Gif,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Image {
  pub id: String,
  pub file_name: String,
  pub url: Option<String>,
  pub content_type: String,
  pub size_bytes: i32,
  pub width: i32,
  pub height: i32,
  pub creator_name: Option<String>,
  pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ImagePage {
  pub data: Vec<Image>,
  pub total: u64,
  pub next_cursor: Option<String>,
  pub prev_cursor: Option<String>,
}
