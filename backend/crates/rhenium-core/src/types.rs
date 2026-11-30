use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroI64;
use ts_rs::TS;
use utoipa::ToSchema;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ToSchema, TS)]
        #[schema(value_type = i64)]
        #[ts(type = "number")]
        pub struct $name(pub NonZeroI64);

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                NonZeroI64::deserialize(deserializer).map(Self)
            }
        }

        impl $name {
            pub fn new(raw: i64) -> Option<Self> {
                NonZeroI64::new(raw).filter(|v| v.get() > 0).map(Self)
            }

            #[inline]
            pub fn get(self) -> i64 {
                self.0.get()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0.get())
            }
        }
    };
}

define_id!(
    UserId,
    "Non-zero positive user identifier (`user_account.id`)."
);
define_id!(
    ProblemId,
    "Non-zero positive problem identifier (`problem.id`)."
);
define_id!(
    ContestId,
    "Non-zero positive contest identifier (`contest.id`)."
);
define_id!(
    SubmissionId,
    "Non-zero positive submission identifier (`submission.id`)."
);
define_id!(
    NoticeId,
    "Non-zero positive notice identifier (`notice.id`)."
);
define_id!(IssueId, "Non-zero positive issue identifier (`issue.id`).");
