use laravel::testing::MakesHttpRequests;

#[tokio::test]
async fn read_only_api_preserves_meanings_and_provenance() {
    let app = lexora_server::application().expect("bundled open dictionary validates");
    app.get("/api/v1/dictionary/search?q=running")
        .await
        .assert_status(200)
        .assert_json_path("data.0.headword", "run")
        .assert_json_path("data.0.kind", "inflection");
    app.get("/api/v1/dictionary/lexemes/wikt:en:run")
        .await
        .assert_status(200)
        .assert_json_path("data.senses.0.part_of_speech", "verb");
    app.get("/api/v1/dictionary/lexemes/missing")
        .await
        .assert_status(404);
    app.get("/api/v1/dictionary/packages")
        .await
        .assert_status(200)
        .assert_json_path("data.0.license", "CC-BY-SA-4.0");
    app.post("/api/v1/saved-words").await.assert_status(404);
}

#[tokio::test]
async fn search_bounds_untrusted_input() {
    let app = lexora_server::application().expect("bundled open dictionary validates");
    app.get("/api/v1/dictionary/search?limit=0")
        .await
        .assert_json_count_at("data", 0);
    app.get(format!("/api/v1/dictionary/search?q={}", "a".repeat(257)))
        .await
        .assert_status(422);
    // Laravel's optional query fields use their defaults for invalid values.
    app.get("/api/v1/dictionary/search?limit=invalid")
        .await
        .assert_status(200);
}
