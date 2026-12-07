use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroI64;
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, utoipa::ToSchema, ts_rs::TS)]
#[schema(value_type = String, format = DateTime)]
#[ts(type = "string")]
pub struct UtcDateTime(time::OffsetDateTime);

impl UtcDateTime {
    pub fn now() -> Self {
        Self(time::OffsetDateTime::now_utc())
    }

    pub fn from_offset(datetime: time::OffsetDateTime) -> Self {
        Self(datetime.to_offset(time::UtcOffset::UTC))
    }

    pub fn from_unix_timestamp(seconds: i64) -> Result<Self, time::error::ComponentRange> {
        time::OffsetDateTime::from_unix_timestamp(seconds).map(Self)
    }

    pub fn unix_timestamp(self) -> i64 {
        self.0.unix_timestamp()
    }

    pub fn into_inner(self) -> time::OffsetDateTime {
        self.0
    }
}

impl From<time::OffsetDateTime> for UtcDateTime {
    fn from(datetime: time::OffsetDateTime) -> Self {
        Self::from_offset(datetime)
    }
}

impl From<UtcDateTime> for time::OffsetDateTime {
    fn from(datetime: UtcDateTime) -> Self {
        datetime.0
    }
}

impl serde::Serialize for UtcDateTime {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        time::serde::rfc3339::serialize(&self.0, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for UtcDateTime {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        time::serde::rfc3339::deserialize(deserializer).map(Self::from_offset)
    }
}

#[cfg(feature = "sqlx")]
impl sqlx::Type<sqlx::Postgres> for UtcDateTime {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        <time::OffsetDateTime as sqlx::Type<sqlx::Postgres>>::type_info()
    }

    fn compatible(ty: &sqlx::postgres::PgTypeInfo) -> bool {
        <time::OffsetDateTime as sqlx::Type<sqlx::Postgres>>::compatible(ty)
    }
}

#[cfg(feature = "sqlx")]
impl sqlx::postgres::PgHasArrayType for UtcDateTime {
    fn array_type_info() -> sqlx::postgres::PgTypeInfo {
        <time::OffsetDateTime as sqlx::postgres::PgHasArrayType>::array_type_info()
    }
}

#[cfg(feature = "sqlx")]
impl<'q> sqlx::Encode<'q, sqlx::Postgres> for UtcDateTime {
    fn encode_by_ref(
        &self,
        buffer: &mut <sqlx::Postgres as sqlx::Database>::ArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <time::OffsetDateTime as sqlx::Encode<'q, sqlx::Postgres>>::encode_by_ref(&self.0, buffer)
    }

    fn size_hint(&self) -> usize {
        <time::OffsetDateTime as sqlx::Encode<'q, sqlx::Postgres>>::size_hint(&self.0)
    }
}

#[cfg(feature = "sqlx")]
impl<'r> sqlx::Decode<'r, sqlx::Postgres> for UtcDateTime {
    fn decode(
        value: <sqlx::Postgres as sqlx::Database>::ValueRef<'r>,
    ) -> Result<Self, sqlx::error::BoxDynError> {
        <time::OffsetDateTime as sqlx::Decode<'r, sqlx::Postgres>>::decode(value)
            .map(Self::from_offset)
    }
}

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
                let raw = i64::deserialize(deserializer)?;
                Self::new(raw).ok_or_else(|| {
                    serde::de::Error::custom("identifier must be a positive integer")
                })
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

        impl TryFrom<i64> for $name {
            type Error = &'static str;

            fn try_from(raw: i64) -> Result<Self, Self::Error> {
                Self::new(raw).ok_or("identifier must be a positive integer")
            }
        }

        impl From<$name> for i64 {
            fn from(value: $name) -> Self {
                value.get()
            }
        }

        #[cfg(feature = "sqlx")]
        impl sqlx::Type<sqlx::Postgres> for $name {
            fn type_info() -> sqlx::postgres::PgTypeInfo {
                <i64 as sqlx::Type<sqlx::Postgres>>::type_info()
            }

            fn compatible(ty: &sqlx::postgres::PgTypeInfo) -> bool {
                <i64 as sqlx::Type<sqlx::Postgres>>::compatible(ty)
            }
        }

        #[cfg(feature = "sqlx")]
        impl sqlx::postgres::PgHasArrayType for $name {
            fn array_type_info() -> sqlx::postgres::PgTypeInfo {
                <i64 as sqlx::postgres::PgHasArrayType>::array_type_info()
            }
        }

        #[cfg(feature = "sqlx")]
        impl<'q> sqlx::Encode<'q, sqlx::Postgres> for $name {
            fn encode_by_ref(
                &self,
                buffer: &mut <sqlx::Postgres as sqlx::Database>::ArgumentBuffer,
            ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
                <i64 as sqlx::Encode<'q, sqlx::Postgres>>::encode_by_ref(&self.get(), buffer)
            }

            fn size_hint(&self) -> usize {
                <i64 as sqlx::Encode<'q, sqlx::Postgres>>::size_hint(&self.get())
            }
        }

        #[cfg(feature = "sqlx")]
        impl<'r> sqlx::Decode<'r, sqlx::Postgres> for $name {
            fn decode(
                value: <sqlx::Postgres as sqlx::Database>::ValueRef<'r>,
            ) -> Result<Self, sqlx::error::BoxDynError> {
                let raw = <i64 as sqlx::Decode<'r, sqlx::Postgres>>::decode(value)?;
                Self::decode_from_i64(raw)
            }
        }

        #[cfg(feature = "sqlx")]
        impl $name {
            fn decode_from_i64(raw: i64) -> Result<Self, sqlx::error::BoxDynError> {
                Self::new(raw).ok_or_else(|| {
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "database identifier must be a positive integer",
                    )) as sqlx::error::BoxDynError
                })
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

#[cfg(test)]
mod tests {
    use super::{ContestId, IssueId, NoticeId, ProblemId, SubmissionId, UserId};
    use serde::de::DeserializeOwned;

    fn check_id<T: DeserializeOwned + serde::Serialize>(value: i64) {
        let encoded = serde_json::to_string(&value).expect("integer serializes");
        let decoded: T = serde_json::from_str(&encoded).expect("positive ID deserializes");
        assert_eq!(
            serde_json::to_string(&decoded).expect("ID serializes"),
            encoded
        );
    }

    fn rejects_invalid_id<T: DeserializeOwned>(value: i64) {
        let encoded = serde_json::to_string(&value).expect("integer serializes");
        assert!(serde_json::from_str::<T>(&encoded).is_err());
    }

    #[test]
    fn all_domain_ids_round_trip_positive_json_integers_and_reject_nonpositive_values() {
        macro_rules! check {
            ($id:ty) => {
                check_id::<$id>(42);
                rejects_invalid_id::<$id>(0);
                rejects_invalid_id::<$id>(-1);
            };
        }
        check!(UserId);
        check!(ProblemId);
        check!(ContestId);
        check!(SubmissionId);
        check!(NoticeId);
        check!(IssueId);
    }

    #[cfg(feature = "sqlx")]
    #[test]
    fn domain_ids_match_postgres_int8_and_encode_positive_values() {
        use sqlx::{postgres::PgArgumentBuffer, Encode, Postgres, Type};

        macro_rules! check {
            ($id:ty) => {
                assert!(<$id as Type<Postgres>>::compatible(&<i64 as Type<
                    Postgres,
                >>::type_info()));
                let id = <$id>::new(42).expect("positive ID is valid");
                assert!(<$id>::decode_from_i64(42).is_ok());
                assert!(<$id>::decode_from_i64(0).is_err());
                assert!(<$id>::decode_from_i64(-1).is_err());
                let mut buffer = PgArgumentBuffer::default();
                assert!(matches!(
                    id.encode_by_ref(&mut buffer),
                    Ok(sqlx::encode::IsNull::No)
                ));
                assert!(!buffer.is_empty());
            };
        }
        check!(UserId);
        check!(ProblemId);
        check!(ContestId);
        check!(SubmissionId);
        check!(NoticeId);
        check!(IssueId);
    }
}
