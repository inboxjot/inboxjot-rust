use std::collections::BTreeMap;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::Inboxjot;
use crate::client::NO_BODY;
use crate::error::Result;

/// The daily counts of sent email. Get it with [`Inboxjot::stats`].
#[derive(Clone, Debug)]
pub struct Stats<'a> {
  client: &'a Inboxjot,
}

impl<'a> Stats<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client }
  }

  /// Gets the email counts of each day in a range.
  pub async fn get(&self, params: &GetStats) -> Result<StatsReport> {
    let path = ["v1", "stats"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }
}

/// The range and the filters of [`Stats::get`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct GetStats {
  /// The first day of the range, as `YYYY-MM-DD`.
  pub from: String,
  /// The last day of the range, as `YYYY-MM-DD`. The range is 1 to 400 days.
  pub to: String,

  /// The IANA time zone of the days, such as `Europe/Berlin`. The API default is
  /// `UTC`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub tz: Option<String>,
  /// A comma-separated list of domain ids. Counts only the emails sent from these
  /// domains.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub domain_ids: Option<String>,
  /// `transactional` or `campaign`. Counts only emails of this kind.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  /// Counts only emails from this source: `api`, `smtp`, `dashboard`, `mcp`,
  /// `campaign` or `automation`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  /// `true` adds the totals of the period before the range in `previous`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub compare: Option<bool>,
}

/// The daily counts of sent email.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StatsReport {
  /// The first day of the range.
  pub from: String,
  /// The last day of the range.
  pub to: String,
  /// The time zone of the days.
  pub tz: String,
  /// The counts of each day in the range.
  pub stats: Vec<DailyStat>,
  /// The totals of the range.
  pub total: StatTotals,
  /// The counts of the period before. `None` unless `compare` is `true`.
  pub previous: Option<PreviousStats>,

  /// Emails sent from each domain in the range.
  pub domains: Vec<DomainSent>,
  /// The links with the most clicks in the range.
  pub links: Vec<LinkClicks>,
  /// Emails sent from each source in the range.
  pub sources: BTreeMap<String, i32>,
  /// When the counts were read.
  pub refreshed_at: String,
}

/// The counts of one day.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DailyStat {
  /// The day, as `YYYY-MM-DD` in the time zone of the report.
  pub day: String,
  /// The counts of the day.
  #[serde(flatten)]
  pub totals: StatTotals,
}

/// Counts of sent email.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StatTotals {
  /// Emails sent.
  pub sent: u64,
  /// Emails delivered.
  pub delivered: u64,
  /// Emails opened at least once.
  pub opened: u64,
  /// Emails with at least one click.
  pub clicked: u64,
  /// Emails that bounced permanently.
  pub bounced: u64,
  /// Emails that bounced for a temporary reason or were rejected for their content.
  pub soft_bounced: u64,
  /// Emails marked as spam.
  pub complained: u64,
  /// Emails that led to an unsubscribe.
  pub unsubscribed: u64,
}

/// The counts of the period before the range.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PreviousStats {
  /// The first day of the previous period.
  pub from: String,
  /// The last day of the previous period.
  pub to: String,
  /// The counts of each day in the previous period.
  pub stats: Vec<DailyStat>,
  /// The totals of the previous period.
  pub total: StatTotals,
}

/// The emails sent from one domain.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DomainSent {
  /// The domain id.
  pub domain_id: String,
  /// Emails sent from the domain in the range.
  pub sent: i32,
}

/// The clicks on one link.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LinkClicks {
  /// The link.
  pub url: String,
  /// Emails with a click on the link in the range.
  pub clicks: i32,
}
