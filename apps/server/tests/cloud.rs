use laravel::testing::MakesHttpRequests;
use lexora_domain::SavedWord;
use lexora_sync::{Change, Replica};
use serde_json::json;

#[tokio::test]
async fn cloud_endpoints_never_accept_unauthenticated_personal_data() {
    let app = lexora_server::application().unwrap();
    app.get("/api/v1/account").await.assert_status(401);
    app.get("/api/v1/sync/pull").await.assert_status(401);
    app.post("/api/v1/ai/translate")
        .json(json!({"text":"Hello","target_language":"zh-CN"}))
        .await
        .assert_status(401);
    app.post("/api/v1/sync/push")
        .json(json!({"events":[]}))
        .await
        .assert_status(401);
}

#[tokio::test]
#[ignore = "requires LEXORA_TEST_DATABASE_URL pointing to an isolated PostgreSQL database"]
async fn postgres_accounts_isolate_payloads_and_retries_are_idempotent() {
    let url =
        std::env::var("LEXORA_TEST_DATABASE_URL").expect("set the isolated test database URL");
    let app = lexora_server::application_with_database(&url).unwrap();
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let username = format!("alice-{suffix}");
    let alice = app
        .post("/api/v1/auth/register")
        .json(json!({"username":username,"password":"integration-test-passphrase"}))
        .await;
    alice.assert_status(200);
    let alice_json = alice.json();
    let alice_token = alice_json["token"].as_str().unwrap();
    app.post("/api/v1/ai/translate")
        .header("authorization", format!("Bearer {alice_token}"))
        .json(json!({"text":"hello", "target_language":"zh-TW"}))
        .await
        .assert_status(422);
    app.post("/api/v1/ai/translate")
        .header("authorization", format!("Bearer {alice_token}"))
        .json(json!({"text":"hello", "target_language":"zh-CN", "note":"private"}))
        .await
        .assert_status(422);
    let bob = app
        .post("/api/v1/auth/register")
        .json(json!({"username":format!("bob-{suffix}"),"password":"integration-test-passphrase"}))
        .await;
    bob.assert_status(200);
    let bob_json = bob.json();
    let bob_token = bob_json["token"].as_str().unwrap();
    app.post("/api/v1/auth/login")
        .json(json!({"username":username,"password":"incorrect-test-password"}))
        .await
        .assert_status(401);
    app.post("/api/v1/auth/login")
        .json(json!({"username":username,"password":"integration-test-passphrase"}))
        .await
        .assert_status(200);
    let dictionary = lexora_dictionary::Dictionary::bundled().unwrap();
    let entry = dictionary.entry("wikt:en:run").unwrap().clone();
    let mut device = Replica::default();
    let event = device
        .enqueue(Change::Save {
            word: SavedWord {
                lexeme_id: entry.id.clone(),
                sense_id: entry.senses[0].id.clone(),
                context: None,
                note: "  Alice 的私人笔记\n".into(),
                created_at: 100,
                updated_at: 100,
            },
            snapshot: Some(Box::new(entry)),
            source: Some(Box::new(dictionary.package().source.clone())),
        })
        .unwrap();
    let payload = json!({"events":[event]});
    for _ in 0..2 {
        app.post("/api/v1/sync/push")
            .header("authorization", format!("Bearer {alice_token}"))
            .json(&payload)
            .await
            .assert_status(200)
            .assert_json_count_at("accepted", 1);
    }
    app.get("/api/v1/sync/pull?cursor=0")
        .header("authorization", format!("Bearer {bob_token}"))
        .await
        .assert_status(200)
        .assert_json_count_at("events", 0);
    let pulled = app
        .get("/api/v1/sync/pull?cursor=0")
        .header("authorization", format!("Bearer {alice_token}"))
        .await;
    pulled
        .assert_status(200)
        .assert_json_count_at("events", 1)
        .assert_json_path("events.0.event.change.word.note", "  Alice 的私人笔记\n");
    let cursor = pulled.json()["next_cursor"].as_u64().unwrap();
    app.get(format!("/api/v1/sync/pull?cursor={cursor}"))
        .header("authorization", format!("Bearer {alice_token}"))
        .await
        .assert_status(200)
        .assert_json_count_at("events", 0);
    let mut collision = payload.clone();
    collision["events"][0]["change"]["word"]["note"] = "changed payload".into();
    app.post("/api/v1/sync/push")
        .header("authorization", format!("Bearer {alice_token}"))
        .json(collision)
        .await
        .assert_status(409);
    app.post("/api/v1/auth/logout")
        .header("authorization", format!("Bearer {alice_token}"))
        .await
        .assert_status(200);
    app.get("/api/v1/account")
        .header("authorization", format!("Bearer {alice_token}"))
        .await
        .assert_status(401);
}

#[tokio::test]
#[ignore = "requires LEXORA_TEST_DATABASE_URL pointing to an isolated PostgreSQL database"]
async fn deleting_account_revokes_every_token_and_cascades_private_events() {
    let app = lexora_server::application_with_database(
        &std::env::var("LEXORA_TEST_DATABASE_URL").unwrap(),
    )
    .unwrap();
    let name = format!("delete-{}", uuid::Uuid::new_v4().simple());
    let password = "delete-test-passphrase";
    let account = app
        .post("/api/v1/auth/register")
        .json(json!({"username":name,"password":password}))
        .await;
    account.assert_status(200);
    let value = account.json();
    let token = value["token"].as_str().unwrap();
    app.post("/api/v1/account/delete")
        .header("authorization", format!("Bearer {token}"))
        .json(json!({"username":name,"password":"incorrect-password"}))
        .await
        .assert_status(401);
    app.get("/api/v1/account")
        .header("authorization", format!("Bearer {token}"))
        .await
        .assert_status(200);
    app.post("/api/v1/account/delete")
        .header("authorization", format!("Bearer {token}"))
        .json(json!({"username":name,"password":password}))
        .await
        .assert_status(200);
    app.get("/api/v1/account")
        .header("authorization", format!("Bearer {token}"))
        .await
        .assert_status(401);
    app.post("/api/v1/auth/login")
        .json(json!({"username":name,"password":password}))
        .await
        .assert_status(401);
}
