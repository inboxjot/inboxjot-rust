mod automations;
mod brands;
mod campaigns;
mod client;
mod contacts;
mod domains;
mod emails;
mod error;
mod events;
mod images;
mod inboxes;
mod messages;
mod segments;
mod shared;
mod templates;
mod threads;
mod topics;
mod webhook_endpoints;

#[cfg(feature = "webhooks")]
pub mod webhooks;

pub use self::automations::{
  AutomationCheckPath, AutomationCondition, AutomationConditions, AutomationDetail,
  AutomationExit, AutomationExitEvent, AutomationListItem, AutomationMatch,
  AutomationOperator, AutomationPage, AutomationProblem, AutomationRule,
  AutomationSegment, AutomationSegmentAction, AutomationSort, AutomationSplitPath,
  AutomationState, AutomationStatus, AutomationStep, AutomationStepStats,
  AutomationTemplate, AutomationTimeoutAction, AutomationTopicAction, AutomationTrigger,
  AutomationWaitDay, AutomationWaitPath, AutomationWaitUnit, AutomationWaitWindow,
  Automations, ListAutomations, UpdateAutomationStatus,
};
pub use self::brands::{Brand, BrandInput, BrandPage, Brands};
pub use self::campaigns::{
  Campaign, CampaignInput, CampaignListItem, CampaignPage, CampaignPauseReason,
  CampaignSort, CampaignStatus, CampaignSummary, CampaignVariant, Campaigns,
  ListCampaigns, Named, QueuedIds, SendCampaign, SendTestCampaign,
};
pub use self::client::{Inboxjot, InboxjotBuilder};
pub use self::contacts::{
  BrandChoice, BrandStatus, Contact, ContactBrand, ContactEvent, ContactEventPage,
  ContactListItem, ContactListPage, ContactSort, ContactStatus, ContactTopic, Contacts,
  CreateContact, EraseContact, ErasureStatus, LastActivity, ListContactEvents,
  ListContacts, QueuedErasure, SavedContact, SegmentRef, TopicChoice, TopicStatus,
  UpdateContact,
};
pub use self::domains::{
  CreateDomain, Domain, DomainListItem, DomainPage, DomainReceiving, DomainRecord,
  DomainStatus, DomainWarmup, Domains, RecordKind, TrackingStatus,
};
pub use self::emails::{
  Attachment, AttachmentInput, AttachmentList, BatchEmail, CanceledEmail, Email,
  EmailPage, EmailSort, EmailSource, EmailStatus, EmailStatusOp, Emails, ListEmails,
  QueuedBatch, QueuedEmail, RescheduledEmail, SendEmail, Tag, TemplateRef, UpdateEmail,
};
pub use self::error::{ApiError, Error, ErrorItem, ErrorName, Result};
pub use self::events::{Event, Events, TrackedBatch, TrackedEvent};
pub use self::images::{
  AddImage, CreateUploadUrl, Image, ImageContentType, ImagePage, ImageType,
  ImageUploadTarget, Images, ListImages, UploadImage,
};
pub use self::inboxes::{
  CreateInbox, GetInboundStats, InboundDailyStat, InboundPreviousStats,
  InboundStatTotals, InboundStatsReport, Inbox, InboxDestination, InboxForwardApprover,
  InboxForwardStatus, InboxPage, InboxPausedBy, InboxStats, InboxStatus,
  InboxWebhookEndpoint, Inboxes, ListInboxes, UpdateInbox,
};
pub use self::messages::{
  DownloadLink, InboundAttachment, InboundAuthentication, InboundDelivery,
  InboundDeliveryStatus, InboundForward, InboundHeader, InboundMessage,
  InboundMessageDetail, InboundMessagePage, InboundMessageStatus, InboundNote,
  InboundNoteAuthor, InboundNoteInput, InboundNoteKey, InboundNotePage, InboundSender,
  InboundStatusReason, InboundTagList, InboundThreadEvent, InboundThreadEventKind,
  InboundThreadTimeline, InboundVerdict, ListMessageTags, ListMessages, Messages,
  ReplyMessage, UpdateMessage,
};
pub use self::segments::{
  AddedMembers, CreateSegment, ListSegmentMembers, ListSegments, RemovedMembers, Segment,
  SegmentConditions, SegmentListItem, SegmentMatch, SegmentMember, SegmentMemberPage,
  SegmentMembers, SegmentOperator, SegmentPage, SegmentRule, SegmentSort, SegmentType,
  Segments, UpdateSegment,
};
pub use self::shared::{
  CreateVersion, DocumentVersion, DocumentVersionDetail, DocumentVersionEditor,
  DocumentVersionEditorKind, DocumentVersionPage, DocumentVersionReason, EmailEditor,
  ListVersions, PageParams, SortDirection, StatusOk, TextMode, UpdateVersion,
  VersionFilter,
};
pub use self::templates::{
  CreateTemplate, ListTemplates, Template, TemplateListItem, TemplatePage, TemplateSort,
  TemplateStats, Templates, UpdateTemplate, UsedCampaign, UsedIn,
};
pub use self::threads::{
  InboundThread, InboundThreadDetail, InboundThreadMessage, InboundThreadMessageKind,
  InboundThreadPage, ListThreads, Threads,
};
pub use self::topics::{
  CreateTopic, Topic, TopicCounts, TopicPage, TopicVisibility, Topics, UpdateTopic,
};
pub use self::webhook_endpoints::{
  CreateWebhookEndpoint, CreatedWebhookEndpoint, EndpointStatus, UpdateWebhookEndpoint,
  WebhookDelivery, WebhookEndpoint, WebhookEndpointDetail, WebhookEndpointListItem,
  WebhookEndpointPage, WebhookEventType, Webhooks,
};
