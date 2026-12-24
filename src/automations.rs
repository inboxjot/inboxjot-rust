use std::collections::BTreeMap;

use reqwest::Method;
use reqwest::header::{HeaderName, IF_MATCH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Inboxjot;
use crate::client::{IDEMPOTENCY_KEY, NO_BODY};
use crate::error::Result;
use crate::segments::SegmentType;
use crate::shared::{SortDirection, StatusOk};

/// Flows that send email when a contact does something. Get it with
/// [`Inboxjot::automations`].
///
/// A new automation is a draft. [`Automations::update_status`] turns it on.
#[derive(Clone, Debug)]
pub struct Automations<'a> {
  client: &'a Inboxjot,
  idempotency_key: Option<String>,
  if_match: Option<String>,
}

impl<'a> Automations<'a> {
  pub(crate) fn new(client: &'a Inboxjot) -> Self {
    Self { client, idempotency_key: None, if_match: None }
  }

  /// Sets the `Idempotency-Key` header for the next write.
  pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
    self.idempotency_key = Some(key.into());
    self
  }

  /// Sends `If-Match` with [`Automations::update`]. The update fails with
  /// [`ErrorName::PreconditionFailed`](crate::ErrorName::PreconditionFailed) when the
  /// automation changed after this [`AutomationDetail::etag`].
  pub fn if_match(mut self, etag: impl Into<String>) -> Self {
    self.if_match = Some(etag.into());
    self
  }

  /// Lists the automations of the workspace, last updated first.
  pub async fn list(&self, params: &ListAutomations) -> Result<AutomationPage> {
    let path = ["v1", "automations"];
    self
      .client
      .send_with_query(Method::GET, &path, Some(params), NO_BODY, None)
      .await
  }

  /// Creates an automation as a draft, with its trigger, steps and exit rules.
  ///
  /// When the steps do not connect, the error lists every problem.
  pub async fn create(&self, automation: &CreateAutomation) -> Result<AutomationDetail> {
    let path = ["v1", "automations"];
    self
      .client
      .send(Method::POST, &path, Some(automation), self.key())
      .await
  }

  /// Gets an automation with its trigger, steps, counts and the problems that stop
  /// it from turning on.
  pub async fn get(&self, automation_id: &str) -> Result<AutomationDetail> {
    let path = ["v1", "automations", automation_id];
    self.client.send(Method::GET, &path, NO_BODY, None).await
  }

  /// Changes the fields that are set. `steps` replaces every step.
  ///
  /// Turn the automation off before you change its trigger, steps or exit rules. When
  /// contacts wait at a step you remove, the update fails with
  /// [`ErrorName::ContactsWaiting`](crate::ErrorName::ContactsWaiting) until you set
  /// [`UpdateAutomation::exit_waiting_contacts`].
  pub async fn update(
    &self,
    automation_id: &str,
    automation: &UpdateAutomation,
  ) -> Result<AutomationDetail> {
    let path = ["v1", "automations", automation_id];
    let headers: Vec<(HeaderName, &str)> =
      [(IDEMPOTENCY_KEY, self.key()), (IF_MATCH, self.if_match.as_deref())]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    self
      .client
      .send_with_headers(Method::PATCH, &path, Some(automation), &headers)
      .await
  }

  /// Deletes an automation and its runs. Turn it off first.
  pub async fn delete(&self, automation_id: &str) -> Result<StatusOk> {
    let path = ["v1", "automations", automation_id];
    self.client.send(Method::DELETE, &path, NO_BODY, self.key()).await
  }

  /// Turns an automation on or off. Runs pause while it is off.
  ///
  /// Before it turns on, Inboxjot runs the same checks as the dashboard. When one
  /// fails, the error names the step to change.
  pub async fn update_status(
    &self,
    automation_id: &str,
    status: &UpdateAutomationStatus,
  ) -> Result<AutomationDetail> {
    let path = ["v1", "automations", automation_id, "status"];
    self.client.send(Method::POST, &path, Some(status), self.key()).await
  }

  fn key(&self) -> Option<&str> {
    self.idempotency_key.as_deref()
  }
}

/// The filters and the page of [`Automations::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ListAutomations {
  /// Text to find in the name, up to 200 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub query: Option<String>,
  /// One status or a comma-separated list of `draft`, `on` and `off`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<String>,

  /// `updated`, `created`, `name` or `entered`. The API default is `updated`.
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
  /// How many automations to return, from 1 to 100. The API default is 50.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub per_page: Option<u32>,
}

/// The automation that [`Automations::create`] makes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CreateAutomation {
  /// The automation name, up to 200 characters.
  pub name: String,
  /// A note about what the automation does, up to 500 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,

  /// What starts a run for a contact.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub trigger: Option<AutomationTrigger>,
  /// Each step by its id, up to 100. The id of a step is the same as its key.
  #[serde(skip_serializing_if = "BTreeMap::is_empty")]
  pub steps: BTreeMap<String, AutomationStep>,
  /// The id of the step that runs first. Required when there are steps.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub first_step_id: Option<String>,
  /// What ends a run early.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub exit: Option<AutomationExit>,
  /// Whether a contact can start a new run after the last one ends.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub allow_reentry: Option<bool>,
}

/// The changes of [`Automations::update`]. A field that is `None` stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct UpdateAutomation {
  /// The automation name, up to 200 characters.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// A note about what the automation does. `Some(None)` clears it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub description: Option<Option<String>>,

  /// What starts a run for a contact. `Some(None)` clears it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub trigger: Option<Option<AutomationTrigger>>,
  /// Replaces every step. Keep the ids of the steps that stay.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub steps: Option<BTreeMap<String, AutomationStep>>,
  /// The id of the step that runs first. `Some(None)` clears it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub first_step_id: Option<Option<String>>,
  /// What ends a run early. `Some(None)` removes it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub exit: Option<Option<AutomationExit>>,
  /// Whether a contact can start a new run after the last one ends.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub allow_reentry: Option<bool>,

  /// `true` removes a step where contacts wait. They leave when the automation turns
  /// on again.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub exit_waiting_contacts: Option<bool>,
}

/// The new status of [`Automations::update_status`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateAutomationStatus {
  /// `On` starts the automation. `Off` stops it.
  pub status: AutomationStatus,
}

/// The status that [`Automations::update_status`] sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationStatus {
  /// Starts the automation.
  On,
  /// Stops the automation.
  Off,
}

/// Whether an automation runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationState {
  /// Never turned on.
  Draft,
  /// Starts runs and moves them on.
  On,
  /// Starts no runs. The runs in progress pause.
  Off,
  /// A status this version of the SDK does not know.
  #[serde(other)]
  Unknown,
}

/// An automation in a list.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationListItem {
  /// The automation id, such as `aut_…`.
  pub id: String,
  /// The automation name.
  pub name: String,
  /// A note about what the automation does.
  pub description: Option<String>,
  /// Whether the automation runs.
  pub status: AutomationState,

  /// What starts a run for a contact. `None` until it is set.
  pub trigger: Option<AutomationTrigger>,
  /// The event name, or the name of the topic or segment in the trigger.
  pub trigger_label: Option<String>,

  /// How many runs started.
  pub entered_count: i32,
  /// How many runs are in progress.
  pub active_count: i32,
  /// How many emails the automation sent.
  pub sent_count: i32,

  /// When it was last turned on. `None` when it was never on.
  pub turned_on_at: Option<String>,
  /// When it was created.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// A page of automations.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationPage {
  /// The automations on this page.
  pub data: Vec<AutomationListItem>,
  /// Send it as `after` for the next page. `None` on the last page.
  pub next_cursor: Option<String>,
  /// Send it as `before` for the page before. `None` on the first page.
  pub prev_cursor: Option<String>,
}

/// An automation with its trigger, steps, counts and problems.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationDetail {
  /// The automation id, such as `aut_…`.
  pub id: String,
  /// The workspace id.
  pub workspace_id: String,
  /// The automation name.
  pub name: String,
  /// A note about what the automation does.
  pub description: Option<String>,
  /// Whether the automation runs.
  pub status: AutomationState,

  /// What starts a run for a contact. `None` until it is set.
  pub trigger: Option<AutomationTrigger>,
  /// The event name, or the name of the topic or segment in the trigger.
  pub trigger_label: Option<String>,
  /// Each step by its id.
  pub steps: BTreeMap<String, AutomationStep>,
  /// The id of the step that runs first.
  pub first_step_id: Option<String>,
  /// What ends a run early. `None` when nothing does.
  pub exit: Option<AutomationExit>,
  /// Whether a contact can start a new run after the last one ends.
  pub allow_reentry: bool,

  /// How many runs started.
  pub entered_count: i32,
  /// How many runs are in progress.
  pub active_count: i32,
  /// How many runs reached the last step.
  pub completed_count: i32,
  /// How many runs stopped before the last step.
  pub exited_count: i32,
  /// How many emails the automation sent.
  pub sent_count: i32,

  /// The templates that the steps send.
  pub templates: Vec<AutomationTemplate>,
  /// The segments that the trigger and the steps use.
  pub segments: Vec<AutomationSegment>,
  /// The counts of each step by its id.
  pub step_stats: BTreeMap<String, AutomationStepStats>,
  /// What stops the automation from turning on. Empty when it can turn on.
  pub problems: Vec<AutomationProblem>,
  /// The version of the automation. Pass it to [`Automations::if_match`].
  pub etag: String,

  /// The id of the user who created it.
  pub creator_id: String,
  /// When it was last turned on. `None` when it was never on.
  pub turned_on_at: Option<String>,
  /// When it was created.
  pub created_at: String,
  /// When it last changed.
  pub updated_at: String,
}

/// What starts a run for a contact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationTrigger {
  /// A run starts when the event arrives.
  Event {
    /// The event name that starts a run, such as `user.created`.
    event: String,
    /// Starts a run only when the event data matches. Rules use `data.<path>` fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    conditions: Option<AutomationConditions>,
  },
  /// A run starts when a contact subscribes to the topic.
  TopicSubscribed {
    /// The topic.
    topic_id: String,
  },
  /// A run starts when a contact is added to the static segment.
  SegmentAdded {
    /// The static segment.
    segment_id: String,
  },
  /// A run starts when a contact starts to match the dynamic segment.
  SegmentMatched {
    /// The dynamic segment.
    segment_id: String,
  },
  /// A run starts on or near a date in a contact property.
  DateProperty {
    /// The key of a date contact property, such as `renews_at`.
    property: String,
    /// Days from the date. `-3` starts a run 3 days before it, and `2` two days after.
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_days: Option<i32>,
    /// The time of day to start runs, such as `09:00`.
    time: String,
    /// The time zone of `time`, such as `America/New_York`.
    time_zone: String,
    /// Matches the month and day every year, such as for a birthday.
    #[serde(skip_serializing_if = "Option::is_none")]
    yearly: Option<bool>,
  },
  /// A trigger this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// One step of an automation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationStep {
  /// Sends a template to the contact.
  SendEmail {
    /// The step id.
    id: String,
    /// The template to send.
    template_id: Option<String>,
    /// The from address. Empty uses the address of the template.
    from: String,
    /// The subject. Empty uses the subject of the template.
    subject: String,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// Waits for a set time.
  Wait {
    /// The step id.
    id: String,
    /// How long to wait. `0` works only with `window`.
    amount: u32,
    /// The unit of `amount`.
    unit: AutomationWaitUnit,
    /// After the wait, goes on only on these days and hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<AutomationWaitWindow>,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// Waits until one of several events arrives.
  WaitForEvent {
    /// The step id.
    id: String,
    /// The events to wait for, each with its own next step. The first one to arrive
    /// and match wins.
    paths: Vec<AutomationWaitPath>,
    /// How long to wait for an event.
    timeout_amount: u32,
    /// The unit of `timeout_amount`.
    timeout_unit: AutomationWaitUnit,
    /// What happens when time runs out.
    #[serde(skip_serializing_if = "Option::is_none")]
    on_timeout: Option<AutomationTimeoutAction>,
    /// The id of the step that runs after a `Branch` timeout.
    #[serde(skip_serializing_if = "Option::is_none")]
    timeout_next: Option<String>,
  },
  /// Sends the contact down the first path they match.
  CheckIf {
    /// The step id.
    id: String,
    /// The paths, checked from top to bottom. With one path it reads as Yes and No.
    paths: Vec<AutomationCheckPath>,
    /// Where contacts go when they match no path.
    no: Option<String>,
  },
  /// Sends a share of the contacts down each path.
  RandomSplit {
    /// The step id.
    id: String,
    /// The paths. A contact always takes the same path of a step.
    paths: Vec<AutomationSplitPath>,
  },
  /// Changes a field of the contact.
  UpdateContact {
    /// The step id.
    id: String,
    /// `first_name`, `last_name` or a contact property key.
    field: String,
    /// The new value. It can use merge tags. An empty value clears the field.
    value: String,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// Subscribes the contact to a topic or unsubscribes them from it.
  UpdateTopic {
    /// The step id.
    id: String,
    /// What to do with the topic.
    action: AutomationTopicAction,
    /// The topic.
    topic_id: Option<String>,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// Adds the contact to a static segment or removes them from it.
  UpdateSegment {
    /// The step id.
    id: String,
    /// What to do with the segment.
    action: AutomationSegmentAction,
    /// The static segment.
    segment_id: Option<String>,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// Records an event for the contact.
  TrackEvent {
    /// The step id.
    id: String,
    /// The event to record, such as `trial.started`.
    event: String,
    /// The event data. Values can use merge tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<BTreeMap<String, String>>,
    /// The id of the step that runs next.
    next: Option<String>,
  },
  /// A step this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// The unit of a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationWaitUnit {
  Minutes,
  Hours,
  Days,
  /// A unit this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// The days and hours a run can go on after a wait, in the contact's time zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationWaitWindow {
  /// The days a run can go on.
  pub days: Vec<AutomationWaitDay>,
  /// When the hours start, such as `09:00`.
  pub start: String,
  /// When the hours end, such as `17:00`.
  pub end: String,
  /// The time zone for contacts without one, such as `America/New_York`.
  pub time_zone: String,
}

/// A day of the week in a wait window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationWaitDay {
  Mon,
  Tue,
  Wed,
  Thu,
  Fri,
  Sat,
  Sun,
  /// A day this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// One event that a `WaitForEvent` step waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationWaitPath {
  /// A name shown on the canvas. Without one, the canvas shows the event name.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// The event to wait for, such as `order.completed`.
  pub event: String,
  /// Takes this path only when the event data matches.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub conditions: Option<AutomationConditions>,
  /// The id of the step that runs next.
  pub next: Option<String>,
}

/// What a `WaitForEvent` step does when time runs out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationTimeoutAction {
  /// Follows the only path.
  Continue,
  /// Follows `timeout_next`.
  Branch,
  /// An action this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// One path of a `CheckIf` step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationCheckPath {
  /// A name shown on the canvas. Without one, the canvas shows the first condition.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// The contact takes this path when they match.
  pub conditions: AutomationConditions,
  /// The id of the step that runs next.
  pub next: Option<String>,
}

/// One path of a `RandomSplit` step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationSplitPath {
  /// A name shown on the canvas. Without one, the canvas shows the percentage.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// The share of contacts that take this path, from 0 to 100.
  pub percent: u32,
  /// The id of the step that runs next.
  pub next: Option<String>,
}

/// What an `UpdateTopic` step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationTopicAction {
  Subscribe,
  Unsubscribe,
  /// An action this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// What an `UpdateSegment` step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationSegmentAction {
  Add,
  Remove,
  /// An action this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// What ends a run early.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationExit {
  /// A run ends as soon as one of these events arrives.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub events: Option<Vec<AutomationExitEvent>>,
  /// A run ends before its next step when these match.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub conditions: Option<AutomationConditions>,
}

/// An event that ends a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationExitEvent {
  /// The event that ends the run, such as `order.completed`.
  pub event: String,
  /// Ends the run only when the event data matches.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub conditions: Option<AutomationConditions>,
}

/// A set of rules that a contact or an event matches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationConditions {
  /// Whether every rule or one rule must match.
  #[serde(rename = "match")]
  pub matching: AutomationMatch,
  /// The rules. A rule can be a group of rules, one level deep.
  pub rules: Vec<AutomationCondition>,
}

/// How many rules of [`AutomationConditions`] must match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationMatch {
  /// Every rule.
  All,
  /// One rule.
  Any,
  /// A value this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// One entry of [`AutomationConditions::rules`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AutomationCondition {
  /// A group of rules.
  Group(AutomationConditions),
  /// One rule.
  Rule(AutomationRule),
}

/// One rule of [`AutomationConditions`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationRule {
  /// The field to check, such as `email`, `property.<key>`, `segment`, `topic`,
  /// `event.<name>`, `data.<path>` or `step.<id>`.
  pub field: String,
  /// How to compare the field.
  pub operator: AutomationOperator,
  /// What to compare with: text, a number, a boolean, a list, a window such as
  /// `{ "count": 2, "days": 30 }`, or a reference such as `{ "ref": "trigger.cart_id" }`.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub value: Option<Value>,
  /// For an `event.<name>` rule: counts only events whose data matches.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub filter: Option<AutomationConditions>,
}

/// How an [`AutomationRule`] compares its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AutomationOperator {
  Is,
  IsNot,
  Contains,
  NotContains,
  StartsWith,
  EndsWith,
  IsSet,
  IsNotSet,
  Equals,
  NotEquals,
  GreaterThan,
  GreaterThanOrEqual,
  LessThan,
  LessThanOrEqual,
  Between,
  Within,
  NotWithin,
  Before,
  After,
  InNext,
  MoreThanAgo,
  Anniversary,
  In,
  NotIn,
  AtLeast,
  Never,
  Happened,
  NotHappened,
  Opened,
  NotOpened,
  Clicked,
  NotClicked,
  /// An operator this version of the SDK does not know.
  #[serde(other, skip_serializing)]
  Unknown,
}

/// A template that a step sends.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationTemplate {
  /// The template id.
  pub id: String,
  /// The template name.
  pub name: String,
  /// The subject of the published template.
  pub subject: String,
  /// The from address of the published template.
  pub from: String,
  /// The preview text of the published template.
  pub preheader: String,
}

/// A segment that the trigger or a step uses.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationSegment {
  /// The segment id.
  pub id: String,
  /// The segment name.
  pub name: String,
  /// Whether the segment is static or dynamic.
  #[serde(rename = "type")]
  pub kind: SegmentType,
}

/// The counts of one step.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationStepStats {
  /// Runs that wait at the step.
  pub waiting: i64,
  /// Emails the step sent.
  pub sent: i64,
  /// Emails of the step that were opened.
  pub opened: i64,
  /// Emails of the step that were clicked.
  pub clicked: i64,
  /// Contacts who unsubscribed from an email of the step.
  pub unsubscribed: i64,
  /// Runs that matched a `CheckIf` step with one path.
  pub yes: u64,
  /// Runs that matched no path of a `CheckIf` step.
  pub no: u64,
  /// Runs that took each path of a `RandomSplit` step or of a `CheckIf` step with
  /// more than one path, in path order.
  pub paths: Vec<u64>,
}

/// A problem that stops an automation from turning on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AutomationProblem {
  /// The step to change. `None` when the problem is not in a step.
  pub step_id: Option<String>,
  /// What to change before the automation can turn on.
  pub message: String,
}
