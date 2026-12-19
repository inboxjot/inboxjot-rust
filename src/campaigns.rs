use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;
use crate::shared::{
  CreateVersion, DocumentVersion, DocumentVersionDetail, DocumentVersionPage,
  EmailEditor, ListVersions, SortDirection, StatusOk, TextMode, UpdateVersion,
};

#[derive(Clone, Debug)]
pub struct Campaigns<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
  variant: Option<CampaignVariant>,
}

impl<'a> Campaigns<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None, variant: None }
  }

  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Sets the side of the A/B test that the version methods read and change:
  /// [`Campaigns::list_versions`], [`Campaigns::create_version`],
  /// [`Campaigns::get_version`], [`Campaigns::update_version`] and
  /// [`Campaigns::restore_version`]. The API default is `A`, the campaign itself.
  pub fn variant(mut self, variant: CampaignVariant) -> Self {
    self.variant = Some(variant);
    self
  }

  pub async fn list(&self, params: &ListCampaigns) -> Result<CampaignPage> {
    let path = ["v1", "campaigns"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  pub async fn create(&self, campaign: &CampaignInput) -> Result<Campaign> {
    let path = ["v1", "campaigns"];
    self
      .client
      .send(Method::POST, &path, Some(campaign), self.key())
      .await
  }

  pub async fn get(&self, campaign_id: &str) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  pub async fn update(
    &self,
    campaign_id: &str,
    campaign: &CampaignInput,
  ) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id];
    self
      .client
      .send(Method::PATCH, &path, Some(campaign), self.key())
      .await
  }

  pub async fn delete(&self, campaign_id: &str) -> Result<StatusOk> {
    let path = ["v1", "campaigns", campaign_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  pub async fn send(&self, campaign_id: &str, send: &SendCampaign) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "send"];
    self.client.send(Method::POST, &path, Some(send), self.key()).await
  }

  pub async fn cancel(&self, campaign_id: &str) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "cancel"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  pub async fn send_test(
    &self,
    campaign_id: &str,
    test: &SendTestCampaign,
  ) -> Result<QueuedIds> {
    let path = ["v1", "campaigns", campaign_id, "test"];
    self.client.send(Method::POST, &path, Some(test), self.key()).await
  }

  /// Pauses a campaign that is sending. The emails that are not sent yet wait until
  /// [`Campaigns::resume`].
  pub async fn pause(&self, campaign_id: &str) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "pause"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Resumes a paused or failed campaign. It sends the emails that are left.
  pub async fn resume(&self, campaign_id: &str) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "resume"];
    self.client.send(Method::POST, &path, NO_BODY, self.key()).await
  }

  /// Gets the A/B test results of a campaign: the counts of each variant and the
  /// winner.
  pub async fn get_ab_test(&self, campaign_id: &str) -> Result<AbTestReport> {
    let path = ["v1", "campaigns", campaign_id, "ab-test"];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Picks the winner of a `winner` A/B test. The test ends and the winner goes to
  /// the rest of the audience.
  pub async fn pick_ab_test_winner(
    &self,
    campaign_id: &str,
    winner: &PickAbTestWinner,
  ) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "ab-test", "winner"];
    self.client.send(Method::POST, &path, Some(winner), self.key()).await
  }

  pub async fn list_versions(
    &self,
    campaign_id: &str,
    params: &ListVersions,
  ) -> Result<DocumentVersionPage> {
    let path = ["v1", "campaigns", campaign_id, "versions"];
    let query = ListVariantVersions { variant: self.variant, params };
    self
      .client
      .send_with_query(Method::GET, &path, Some(&query), NO_BODY, None)
      .await
  }

  pub async fn create_version(
    &self,
    campaign_id: &str,
    version: &CreateVersion,
  ) -> Result<DocumentVersion> {
    let path = ["v1", "campaigns", campaign_id, "versions"];
    let query = self.variant_query();
    self
      .client
      .send_with_query(Method::POST, &path, Some(&query), Some(version), self.key())
      .await
  }

  pub async fn get_version(
    &self,
    campaign_id: &str,
    version_id: &str,
  ) -> Result<DocumentVersionDetail> {
    let path = ["v1", "campaigns", campaign_id, "versions", version_id];
    let query = self.variant_query();
    self
      .client
      .send_with_query(Method::GET, &path, Some(&query), NO_BODY, None)
      .await
  }

  pub async fn update_version(
    &self,
    campaign_id: &str,
    version_id: &str,
    version: &UpdateVersion,
  ) -> Result<DocumentVersion> {
    let path = ["v1", "campaigns", campaign_id, "versions", version_id];
    let query = self.variant_query();
    self
      .client
      .send_with_query(Method::PATCH, &path, Some(&query), Some(version), self.key())
      .await
  }

  pub async fn restore_version(
    &self,
    campaign_id: &str,
    version_id: &str,
  ) -> Result<Campaign> {
    let path = ["v1", "campaigns", campaign_id, "versions", version_id, "restore"];
    let query = self.variant_query();
    self
      .client
      .send_with_query(Method::POST, &path, Some(&query), NO_BODY, self.key())
      .await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }

  fn variant_query(&self) -> VariantQuery {
    VariantQuery { variant: self.variant }
  }
}

#[derive(Serialize)]
struct VariantQuery {
  #[serde(skip_serializing_if = "Option::is_none")]
  variant: Option<CampaignVariant>,
}

#[derive(Serialize)]
struct ListVariantVersions<'a> {
  #[serde(skip_serializing_if = "Option::is_none")]
  variant: Option<CampaignVariant>,
  #[serde(flatten)]
  params: &'a ListVersions,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SendCampaign {
  /// An ISO 8601 time to start sending. With `send_in_contact_time_zone`, a local
  /// time without an offset, such as `2026-10-22T09:00`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub scheduled_at: Option<String>,
  /// `true` sends at `scheduled_at` in each contact's own time zone. A contact with
  /// no time zone gets it at that time in `time_zone`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub send_in_contact_time_zone: Option<bool>,
  /// Your time zone, such as `America/New_York`. Required with
  /// `send_in_contact_time_zone`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub time_zone: Option<String>,

  /// Sends to more of the audience each day, starting at `scheduled_at` or now.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub gradual: Option<GradualSendInput>,
  /// Changes the A/B test settings in the same call, for a campaign with Variant B.
  /// A send in each contact's time zone or a gradual send allows only `Split`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ab_test: Option<SendAbTest>,
}

/// The gradual send of [`SendCampaign`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GradualSendInput {
  /// Emails on the first day: 25, 50, 100, 250 or 500.
  pub first_day: i32,
  /// How the daily volume grows. The last day sends the rest of the audience.
  pub growth: GradualGrowth,
}

/// The A/B test settings of [`SendCampaign`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SendAbTest {
  /// How the test splits the audience.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub mode: Option<AbTestMode>,
  /// For `Winner`: the share of the audience in the test group, 10 to 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub test_percent: Option<i32>,
  /// For `Winner`: how long the test runs before the winner goes out, 60 to 10,080
  /// minutes.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub test_minutes: Option<i32>,
}

/// How the daily volume of a gradual send grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum GradualGrowth {
  /// The same volume every day.
  #[serde(rename = "fixed")]
  Fixed,
  /// 1.25 times the volume of the day before.
  #[serde(rename = "1.25x")]
  OneAndQuarter,
  /// 1.5 times the volume of the day before.
  #[serde(rename = "1.5x")]
  OneAndHalf,
  /// 1.75 times the volume of the day before.
  #[serde(rename = "1.75x")]
  OneAndThreeQuarters,
  /// 2 times the volume of the day before.
  #[serde(rename = "2x")]
  Double,
  /// A growth this version of the SDK does not know.
  #[serde(other, rename = "unknown")]
  Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SendTestCampaign {
  pub to: Vec<String>,
  /// `A` sends the campaign itself, and `B` sends Variant B of its A/B test. The API
  /// default is `A`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub variant: Option<CampaignVariant>,
}

/// The side of an A/B test that [`Campaigns::send_test`] sends, that
/// [`Campaigns::pick_ab_test_winner`] picks and that [`Campaigns::variant`] sets for
/// the version methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CampaignVariant {
  /// The campaign itself.
  A,
  /// Variant B of the A/B test.
  B,
}

/// The choice of [`Campaigns::pick_ab_test_winner`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PickAbTestWinner {
  /// The variant to send to the rest of the audience.
  pub variant: CampaignVariant,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[allow(clippy::option_option)]
pub struct CampaignInput {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub from: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reply_to: Option<Option<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub subject: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preheader: Option<String>,

  /// `Visual` keeps the email as editor blocks, and `Html` keeps
  /// [`CampaignInput::html`] as written. A new campaign defaults to `Visual`. A change
  /// keeps the current editor unless you send this.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub editor: Option<EmailEditor>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  /// The plain text part of an HTML email. `Some(None)` makes it from the HTML.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub text: Option<Option<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub content: Option<Map<String, Value>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub template_id: Option<Option<String>>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub include_segment_ids: Option<Vec<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub exclude_segment_ids: Option<Vec<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub topic_id: Option<String>,

  /// An A/B test against Variant B. `Some(Some(..))` adds Variant B as a copy of the
  /// campaign when there is none, then applies the changes. `Some(None)` removes
  /// Variant B and the test.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ab_test: Option<Option<AbTestInput>>,
  /// UTM parameters for every web link in the email. `Some(Some(..))` turns them on
  /// or changes values. `Some(None)` turns them off.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub utm: Option<Option<UtmInput>>,
}

/// The A/B test of [`CampaignInput`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AbTestInput {
  /// How the test splits the audience. A new test defaults to `Winner`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub mode: Option<AbTestMode>,
  /// For `Winner`: the share of the audience in the test group, 10 to 50. A new test
  /// defaults to 20.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub test_percent: Option<i32>,
  /// For `Winner`: how long the test runs before the winner goes out, 60 to 10,080
  /// minutes. A new test defaults to 240.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub test_minutes: Option<i32>,
  /// Changes to Variant B. A new Variant B starts as a copy of the campaign subject,
  /// preview text and body.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub b: Option<AbTestVariantInput>,
}

/// The changes to Variant B in [`AbTestInput`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[allow(clippy::option_option)]
pub struct AbTestVariantInput {
  /// The subject of Variant B.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub subject: Option<String>,
  /// The preview text of Variant B.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preheader: Option<String>,

  /// `Visual` keeps Variant B as editor blocks, and `Html` keeps its HTML as written.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub editor: Option<EmailEditor>,
  /// The whole of Variant B as HTML.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  /// The plain text part of an HTML variant. `Some(None)` makes it from the HTML.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub text: Option<Option<String>>,
  /// The editor document of Variant B. When you send both, `html` wins.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub content: Option<Map<String, Value>>,
}

/// The UTM parameters of [`CampaignInput`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct UtmInput {
  /// The `utm_source` value, 1 to 200 characters. The API default is `inboxjot`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  /// The `utm_medium` value, 1 to 200 characters. The API default is `email`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub medium: Option<String>,
  /// The `utm_campaign` value, 1 to 200 characters. The API default is the campaign
  /// name.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub campaign: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListCampaigns {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<String>,

  #[serde(skip_serializing_if = "Option::is_none")]
  pub sort: Option<CampaignSort>,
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
pub enum CampaignSort {
  Sent,
  Name,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Named {
  pub id: String,
  pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Campaign {
  pub id: String,
  pub name: String,
  pub status: CampaignStatus,

  pub from: String,
  pub reply_to: Option<String>,
  pub subject: String,
  pub preheader: String,
  /// `Visual` when the email is editor blocks, or `Html` when its HTML is kept as
  /// written.
  pub editor: EmailEditor,
  pub html: Option<String>,
  pub text: Option<String>,
  /// `Custom` when the plain text of an HTML email was written, otherwise
  /// `Generated`.
  pub text_mode: TextMode,

  pub template_id: Option<String>,
  pub template: Option<Named>,
  pub include_segment_ids: Vec<String>,
  pub include_segments: Vec<Named>,
  pub exclude_segment_ids: Vec<String>,
  pub exclude_segments: Vec<Named>,
  pub topic_id: String,
  pub topic: Option<Named>,

  pub audience_count: Option<i32>,
  pub queued_count: i32,
  pub skipped_count: i32,
  pub paused_reason: Option<CampaignPauseReason>,
  pub failure_reason: Option<String>,

  pub scheduled_at: Option<String>,
  pub started_at: Option<String>,
  pub completed_at: Option<String>,
  /// Whether it goes out at `local_send_at` in each contact's own time zone.
  pub send_in_contact_time_zone: bool,
  /// The local time each contact gets it, without an offset, when it goes out in
  /// each contact's time zone.
  pub local_send_at: Option<String>,
  /// The time zone used for contacts with no time zone, when it goes out in each
  /// contact's time zone.
  pub time_zone: Option<String>,

  /// The A/B test against Variant B. `None` when the campaign has no Variant B.
  pub ab_test: Option<AbTest>,
  /// The picked winner of a `Winner` A/B test.
  pub ab_winner: Option<AbTestWinner>,
  /// How the campaign spreads its audience over several days. `None` when it sends
  /// to everyone at once.
  pub gradual: Option<GradualSend>,
  /// The UTM parameters added to every web link in the email. `None` when the
  /// campaign adds none.
  pub utm: Option<Utm>,

  pub created_at: String,
  pub updated_at: String,
}

/// The A/B test of a campaign.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbTest {
  /// How the test splits the audience.
  pub mode: AbTestMode,
  /// For `Winner`: the share of the audience in the test group, 10 to 50.
  pub test_percent: i32,
  /// For `Winner`: how long the test runs before the winner goes out, in minutes.
  pub test_minutes: i32,
  /// Variant B. Variant A is the campaign itself.
  pub b: AbTestVariant,
}

/// Variant B of an A/B test.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbTestVariant {
  /// The subject of this variant.
  pub subject: String,
  /// The preview text of this variant.
  pub preheader: String,
  /// `Visual` when the variant is editor blocks, or `Html` when its HTML is kept as
  /// written.
  pub editor: EmailEditor,
  /// The HTML of this variant. `None` before there is content.
  pub html: Option<String>,
  /// The plain text version.
  pub text: Option<String>,
  /// `Custom` when the plain text of an HTML variant was written, otherwise
  /// `Generated`.
  pub text_mode: TextMode,
  /// The editor document of this variant. `None` when the response leaves it out.
  #[serde(default)]
  pub content: Option<Map<String, Value>>,
}

/// How a campaign spreads its audience over several days.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GradualSend {
  /// Emails on the first day: 25, 50, 100, 250 or 500.
  pub first_day: i32,
  /// How the daily volume grows. The last day sends the rest of the audience.
  pub growth: GradualGrowth,
  /// Emails sent before the plan restarted after a pause of 7 days or more.
  pub restart_offset: i32,
}

/// The UTM parameters that a campaign adds to every web link.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Utm {
  /// The `utm_source` value.
  pub source: String,
  /// The `utm_medium` value.
  pub medium: String,
  /// The `utm_campaign` value.
  pub campaign: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampaignListItem {
  pub id: String,
  pub name: String,
  pub status: CampaignStatus,
  pub subject: String,

  pub include_segments: Vec<Named>,
  pub exclude_segments: Vec<Named>,
  pub topic: Option<Named>,

  pub audience_count: Option<i32>,
  pub queued_count: i32,
  pub skipped_count: i32,
  pub paused_reason: Option<CampaignPauseReason>,

  pub scheduled_at: Option<String>,
  pub started_at: Option<String>,
  pub completed_at: Option<String>,
  pub created_at: String,
  pub updated_at: String,

  pub stats: Option<CampaignSummary>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampaignSummary {
  pub delivered: i32,
  pub opened: i32,
  pub clicked: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampaignPage {
  pub data: Vec<CampaignListItem>,
  pub next_cursor: Option<String>,
  pub prev_cursor: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CampaignStatus {
  Draft,
  Scheduled,
  Sending,
  Paused,
  Failed,
  Sent,
  Canceled,
  #[serde(other)]
  Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CampaignPauseReason {
  Manual,
  DailyLimit,
  Gradual,
  BounceRate,
  ComplaintRate,
  SendingPaused,
  DomainUnverified,
  NoPlan,
  PlanLimit,
  #[serde(other)]
  Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct QueuedIds {
  pub ids: Vec<String>,
}

/// The A/B test results of a campaign.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbTestReport {
  /// How the test splits the audience.
  pub mode: AbTestMode,
  /// For `Winner`: the share of the audience in the test group.
  pub test_percent: i32,
  /// For `Winner`: how long the test runs, in minutes.
  pub test_minutes: i32,
  /// For `Winner`: when the test ends and the winner goes to the rest. The test time
  /// starts when the whole test group has gone out. `None` until then.
  pub ends_at: Option<String>,

  /// The variant that won. `None` until there is a winner.
  pub winner: Option<AbTestWinner>,
  /// Whether the difference in click rate is likely real (a two-proportion test at
  /// p < 0.05). When `false`, show "No clear difference".
  pub is_significant: bool,

  /// Variant A: the campaign subject, preview text and body, and its results.
  pub a: AbTestVariantReport,
  /// Variant B: its subject, preview text and body, and its results.
  pub b: AbTestVariantReport,
}

/// How an A/B test splits the audience.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AbTestMode {
  /// A goes to half the audience and B to the other half.
  Split,
  /// A and B go to a test group, then the variant with more human clicks goes to
  /// the rest.
  Winner,
  /// A mode this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// The variant that won an A/B test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AbTestWinner {
  /// The campaign itself.
  A,
  /// Variant B of the A/B test.
  B,
  /// A variant this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// One variant of an A/B test and its results.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbTestVariantReport {
  /// The subject of this variant.
  pub subject: String,
  /// The preview text of this variant.
  pub preheader: String,
  /// The HTML of this variant's body, with variables kept as placeholders. `None`
  /// before there is content.
  pub html: Option<String>,

  /// Emails sent.
  pub sent: u64,
  /// Emails delivered.
  pub delivered: u64,
  /// Emails opened by a person. Opens by Apple Mail Privacy Protection and link
  /// scanners are left out.
  pub opened: u64,
  /// Emails clicked by a person. Clicks by link scanners are left out.
  pub clicked: u64,
}
