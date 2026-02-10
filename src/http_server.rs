use axum::{
    extract::State,
    response::{IntoResponse, Json},
    routing::get,
    Router,
};
use serde::Serialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tracing::info;

#[derive(Clone)]
pub struct ServerState {
    pub start_time: String,
    pub exe_dir: PathBuf,
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub start_time: String,
}

pub async fn start_server(port: u16) -> Result<(), String> {
    let addr: SocketAddr = format!("0.0.0.0:{}", port).parse().unwrap();
    let listener = TcpListener::bind(addr).await.map_err(|e| format!("绑定端口失败: {}", e))?;

    // 获取 exe 所在目录
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("无法获取 exe 路径: {}", e))?;
    let exe_dir = exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "无法获取 exe 目录".to_string())?;

    let state = ServerState {
        start_time: chrono::Local::now().to_rfc3339(),
        exe_dir,
    };

    let app = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .nest_service("/files", tower_http::services::ServeDir::new(state.exe_dir.clone()))
        .fallback(serve_file)
        .with_state(state);

    info!("HTTP 服务已启动，监听端口: {}", port);
    info!("访问 http://localhost:{} 查看服务", port);

    axum::serve(listener, app)
        .await
        .map_err(|e| format!("服务运行出错: {}", e))
}

async fn root() -> &'static str {
    "Port Manager HTTP Service"
}

async fn health(State(state): State<ServerState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        start_time: state.start_time,
    })
}

async fn serve_file(
    State(state): State<ServerState>,
    uri: axum::http::Uri,
) -> impl IntoResponse {
    let path = uri.path();
    let path = path.trim_start_matches('/');

    // 如果路径为空，返回首页
    if path.is_empty() {
        return "Port Manager HTTP Service".into_response();
    }

    let file_path = state.exe_dir.join(path);

    // 检查文件是否存在
    if !file_path.exists() {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }

    // 返回文件
    match tokio::fs::read(file_path).await {
        Ok(contents) => {
            let mime = mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string();
            axum::response::Response::builder()
                .header("Content-Type", mime)
                .body(contents.into())
                .unwrap()
        }
        Err(_) => axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
