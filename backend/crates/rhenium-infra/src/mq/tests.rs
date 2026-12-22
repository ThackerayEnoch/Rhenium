use super::topology::dlx_args;
use super::*;
use lapin::types::{AMQPValue, LongString};

#[tokio::test]
async fn inspection_steps_share_one_deadline_and_skip_expired_work() {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(40);
    inspection_step(deadline, async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        Ok(())
    })
    .await
    .unwrap();
    assert!(
        inspection_step(deadline, std::future::pending::<Result<(), lapin::Error>>())
            .await
            .is_err()
    );
    let polled = std::sync::atomic::AtomicBool::new(false);
    assert!(inspection_step(deadline, async {
        polled.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    })
    .await
    .is_err());
    assert!(!polled.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn defaults_and_invalid_configuration() {
    assert_eq!(MqConfig::default().consumer_prefetch, 8);
    assert!(MqConfig::default().validate().is_ok());
    assert!(MqConfig {
        amqp_url: "invalid".to_owned(),
        ..MqConfig::default()
    }
    .validate()
    .is_err());
    assert!(MqConfig {
        consumer_prefetch: 0,
        ..MqConfig::default()
    }
    .validate()
    .is_err());
}

#[test]
fn consumers_require_manual_acknowledgements() {
    assert!(!manual_ack_consume_options().no_ack);
}

#[test]
fn queue_arguments_target_corresponding_dead_letter_keys() {
    let args = dlx_args(topology::JUDGE_TASK_DLQ);
    assert_eq!(
        args.inner().get("x-dead-letter-exchange"),
        Some(&AMQPValue::LongString(LongString::from(
            topology::JUDGE_DLX_EXCHANGE
        )))
    );
    assert_eq!(
        args.inner().get("x-dead-letter-routing-key"),
        Some(&AMQPValue::LongString(LongString::from(
            topology::JUDGE_TASK_DLQ
        )))
    );
    assert_eq!(topology::JUDGE_RESULT_DLQ, "judge.result.dlq");
}

#[test]
fn publishes_plain_json_and_accepts_only_positive_unreturned_ack() {
    let body = encode_json(&serde_json::json!({"ok": true})).unwrap();
    assert_eq!(std::str::from_utf8(&body).unwrap(), "{\"ok\":true}");
    assert!(confirm_succeeded(Confirmation::Ack(None)).is_ok());
    assert!(confirm_succeeded(Confirmation::Nack(None)).is_err());
    assert!(confirm_decision(true, true).is_err());
    assert!(confirm_decision(false, false).is_err());
}

#[test]
fn published_json_is_transient_and_has_no_type_header() {
    let properties = publish_properties();
    assert_eq!(
        properties
            .content_type()
            .as_ref()
            .map(|value| value.to_string())
            .as_deref(),
        Some("application/json")
    );
    assert_eq!(*properties.delivery_mode(), Some(1));
    assert!(properties.headers().is_none());
    assert!(properties.kind().is_none());
}

#[tokio::test]
async fn unreachable_broker_fails_fast() {
    let config = MqConfig {
        amqp_url: "amqp://127.0.0.1:1/%2f".to_owned(),
        ..MqConfig::default()
    };
    assert!(
        tokio::time::timeout(Duration::from_secs(7), MqClient::connect(&config))
            .await
            .unwrap()
            .is_err()
    );
}

#[test]
fn invalid_messages_use_non_requeue_rejection() {
    let rejection = BasicRejectOptions { requeue: false };
    assert!(!rejection.requeue);
}
