use super::*;

#[tokio::test]
async fn the_sampler_delivers_a_performance_sample() {
    let app = app();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let req = get_req("/api/admin/performance", "127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let sample: serde_json::Value = serde_json::from_slice(&body).unwrap();
        if sample["memory_total_mb"].as_u64().is_some_and(|mb| mb > 0) {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{sample}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
