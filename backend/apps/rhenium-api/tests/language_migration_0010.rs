use serde_json::Value;
use sqlx::{postgres::PgConnectOptions, AssertSqlSafe, Connection, PgConnection};
use std::{env, path::Path};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const INIT: &str = include_str!("../../../../db/DB_init.sql");
const SEED: &str = include_str!("../../../../db/seed/001_init_rbac_languages.sql");
const CATALOG: [&str; 12] = [
    "C++ 11",
    "C++ 11 With O2",
    "C++ 17",
    "C++ 17 With O2",
    "C++ 20",
    "C++ 20 With O2",
    "C 11",
    "C 11 With O2",
    "Python 3",
    "Java 17",
    "Rust",
    "Go",
];

const FIXTURE: &str = "
INSERT INTO problem (id, title, spj_language) VALUES
    (1000, 'Python only', NULL), (1001, 'Unlinked', NULL),
    (1002, 'Restore O2', E'\\tC++20\\tWith  O2 '), (1003, 'Deduplicate', 'C++');
INSERT INTO contest (id, creator_id, title, start_time, end_time)
VALUES (101, 1, 'C only', now(), now()), (102, 1, 'Restore O2', now(), now()),
       (103, 1, 'Deduplicate', now(), now());
INSERT INTO contest_problem (contest_id, problem_id, display_seq) VALUES
    (101, 1000, 1), (102, 1002, 1), (103, 1003, 1);
UPDATE language SET is_enabled = FALSE WHERE name IN ('C++ 17 With O2', 'C++ 20 With O2');
DELETE FROM language WHERE name IN ('C++ 11 With O2', 'C 11 With O2');
INSERT INTO language (name, is_enabled) VALUES ('CPP', TRUE), ('python3', FALSE);
INSERT INTO problem_language (problem_id, language_id)
SELECT cases.id, language.id FROM (VALUES
    (1000, 'Python 3'), (1002, 'C++ 17 With O2'), (1002, 'C++ 20 With O2'),
    (1003, 'CPP'), (1003, 'C++ 11')) AS cases(id, name) JOIN language USING (name);
INSERT INTO contest_language (contest_id, language_id)
SELECT cases.id, language.id FROM (VALUES
    (101, 'C 11'), (102, 'C++ 17 With O2'), (102, 'C++ 20 With O2'),
    (103, 'CPP'), (103, 'C++ 11')) AS cases(id, name) JOIN language USING (name);
INSERT INTO submission (id, problem_id, user_id, language_id, code, client_ip)
SELECT 1, 1003, 1, id, 'int main() {}', '127.0.0.1' FROM language WHERE name = 'CPP';
";

#[tokio::test]
#[ignore = "requires an empty, disposable PostgreSQL database named rhenium_language_0010_*"]
async fn guarded_upgrade_preserves_whitelists_and_is_write_free_on_retry() -> TestResult {
    let options: PgConnectOptions = env::var("LANGUAGE_0010_DATABASE_URL")?.parse()?;
    assert!(options
        .get_database()
        .is_some_and(|name| name.starts_with("rhenium_language_0010_")));
    let mut pg = PgConnection::connect_with(&options).await?;
    execute(&mut pg, INIT).await?;
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT filename FROM schema_migrations WHERE version = 10"
        )
        .fetch_one(&mut pg)
        .await?,
        "0010_expand_language_catalog.sql"
    );
    let fresh = catalog(&mut pg).await?;
    assert_catalog(&fresh);

    let mut seed = pg.begin().await?;
    execute(&mut seed, "DELETE FROM language").await?;
    execute(&mut seed, SEED).await?;
    assert_eq!(catalog(&mut seed).await?, fresh);
    seed.rollback().await?;

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../db/migrations/0010_expand_language_catalog.sql");
    let migration = tokio::fs::read_to_string(path).await?;
    let fresh = snapshot(&mut pg).await?;
    execute(&mut pg, migration.as_str()).await?;
    assert_eq!(snapshot(&mut pg).await?, fresh);
    let catalog_epoch = sqlx::query_scalar::<_, i64>(
        "SELECT version FROM cache_epoch WHERE scope = 'languages_global' AND entity_id = 0",
    )
    .fetch_one(&mut pg)
    .await?;
    execute(&mut pg, FIXTURE).await?;
    for (setup, details) in [
        (
            "DELETE FROM problem_language WHERE problem_id = 1003 AND language_id =
                (SELECT id FROM language WHERE name = 'C++ 11');
             DELETE FROM contest_language WHERE contest_id = 103 AND language_id =
                (SELECT id FROM language WHERE name = 'CPP');",
            &["missing_canonical_link", "problem", "1003", "CPP", "C++ 11"][..],
        ),
        (
            "INSERT INTO problem_language (problem_id, language_id)
             SELECT 1001, id FROM language WHERE name = 'python3';",
            &[
                "missing_canonical_link",
                "problem",
                "1001",
                "python3",
                "Python 3",
            ][..],
        ),
        (
            "UPDATE language SET is_enabled = FALSE WHERE name = 'C++ 11';",
            &[
                "gained_enabled_language",
                "problem",
                "contest",
                "contest_problem",
                "C++ 11",
            ][..],
        ),
    ] {
        let mut fixture = pg.begin().await?;
        execute(&mut fixture, setup).await?;
        let before = snapshot(&mut fixture).await?;
        let mut attempt = fixture.begin().await?;
        let result = execute(&mut attempt, migration.as_str()).await;
        attempt.rollback().await?;
        let Err(error) = result else {
            return Err("unsafe migration unexpectedly succeeded".into());
        };
        let message = error.to_string();
        for detail in details {
            assert!(message.contains(detail), "missing {detail:?} in {message}");
        }
        assert_eq!(snapshot(&mut fixture).await?, before);
        fixture.rollback().await?;
        eprintln!("guard refused fixture: {message}");
    }

    let o2_ids = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, name FROM language WHERE name IN ('C++ 17 With O2', 'C++ 20 With O2') ORDER BY name",
    ).fetch_all(&mut pg).await?;
    execute(&mut pg, migration.as_str()).await?;
    assert_catalog(&catalog(&mut pg).await?);
    let enabled_o2_ids = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, name FROM language WHERE name IN ('C++ 17 With O2', 'C++ 20 With O2') AND is_enabled ORDER BY name",
    ).fetch_all(&mut pg).await?;
    assert_eq!(o2_ids, enabled_o2_ids);
    let problems = sqlx::query_as::<_, (i64, String)>(
        "SELECT problem_id, name FROM problem_language JOIN language ON language.id = language_id ORDER BY 1, 2",
    ).fetch_all(&mut pg).await?;
    assert_eq!(
        problems,
        [
            (1000, "Python 3".to_owned()),
            (1002, "C++ 17 With O2".to_owned()),
            (1002, "C++ 20 With O2".to_owned()),
            (1003, "C++ 11".to_owned()),
        ]
    );
    let contests = sqlx::query_as::<_, (i64, String)>(
        "SELECT contest_id, name FROM contest_language JOIN language ON language.id = language_id ORDER BY 1, 2",
    ).fetch_all(&mut pg).await?;
    assert_eq!(
        contests,
        [
            (101, "C 11".to_owned()),
            (102, "C++ 17 With O2".to_owned()),
            (102, "C++ 20 With O2".to_owned()),
            (103, "C++ 11".to_owned()),
        ]
    );
    let checker = sqlx::query_as::<_, (String, i64)>(
        "SELECT spj_language, judge_version FROM problem WHERE spj_language IS NOT NULL ORDER BY id",
    ).fetch_all(&mut pg).await?;
    assert_eq!(
        checker,
        [("C++ 20 With O2".to_owned(), 2), ("C++ 11".to_owned(), 2)]
    );
    assert_eq!(sqlx::query_scalar::<_, String>(
        "SELECT name FROM submission JOIN language ON language.id = language_id WHERE submission.id = 1",
    ).fetch_one(&mut pg).await?, "C++ 11");
    let epochs = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT scope, entity_id, version FROM cache_epoch WHERE scope IN
         ('languages_global', 'problem_detail', 'contest_detail') ORDER BY 1, 2",
    )
    .fetch_all(&mut pg)
    .await?;
    assert_eq!(
        epochs,
        [
            ("contest_detail".to_owned(), 102, 1),
            ("contest_detail".to_owned(), 103, 1),
            ("languages_global".to_owned(), 0, catalog_epoch + 1),
            ("problem_detail".to_owned(), 1002, 1),
            ("problem_detail".to_owned(), 1003, 1),
        ]
    );
    let first = snapshot(&mut pg).await?;
    execute(&mut pg, migration.as_str()).await?;
    assert_eq!(snapshot(&mut pg).await?, first);
    eprintln!("fresh seed, authorized restoration, pure deduplication, SPJ and strict write-free retry verified");
    Ok(())
}

async fn execute(pg: &mut PgConnection, statement: &str) -> TestResult {
    sqlx::raw_sql(AssertSqlSafe(statement)).execute(pg).await?;
    Ok(())
}

async fn catalog(pg: &mut PgConnection) -> TestResult<Vec<(String, bool, Option<String>, i32)>> {
    Ok(sqlx::query_as(
        "SELECT name, is_spj, compile_command, sort_order FROM language
                       WHERE is_enabled ORDER BY sort_order, id",
    )
    .fetch_all(pg)
    .await?)
}

fn assert_catalog(languages: &[(String, bool, Option<String>, i32)]) {
    assert_eq!(
        languages
            .iter()
            .map(|row| row.0.as_str())
            .collect::<Vec<_>>(),
        CATALOG
    );
    for (name, is_spj, command, _) in languages {
        assert_eq!(*is_spj, name.starts_with("C++"));
        assert_eq!(
            command
                .as_deref()
                .is_some_and(|cmd| cmd.split_whitespace().any(|arg| arg == "-O2")),
            name.ends_with(" With O2")
        );
    }
}

async fn snapshot(pg: &mut PgConnection) -> TestResult<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
          'language', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY id) FROM language t),
          'problem', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY id) FROM problem t),
          'contest', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY id) FROM contest t),
          'problem_language', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY problem_id, language_id) FROM problem_language t),
          'contest_language', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY contest_id, language_id) FROM contest_language t),
          'submission', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY id) FROM submission t),
          'cache_epoch', (SELECT jsonb_agg(jsonb_build_array(to_jsonb(t), xmin::text, ctid::text) ORDER BY scope, entity_id) FROM cache_epoch t),
          'language_sequence', (SELECT jsonb_build_array(last_value, is_called) FROM language_id_seq))",
    ).fetch_one(pg).await?)
}
