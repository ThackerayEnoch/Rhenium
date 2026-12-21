use rhenium_auth::PasswordPolicyConfig;
use rhenium_user::admin::import::FixedInitialPassword;

pub(super) fn load(policy: PasswordPolicyConfig) -> FixedInitialPassword {
    FixedInitialPassword::configured(
        std::env::var("ADMIN_BATCH_FIXED_INITIAL_PASSWORD").ok(),
        policy,
    )
}
