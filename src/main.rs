mod http_server;
mod process_killer;

use process_killer::{find_pid_on_port, kill_process_on_port};
use tokio::signal;
use tracing::{error, info, Level};
use tracing_subscriber;

const PORT: u16 = 8080;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_max_level(Level::INFO)
        .init();

    info!("端口管理服务启动中...");

    // 检查端口是否被占用，如果被占用则终止进程
    if let Some(pid) = find_pid_on_port(PORT) {
        info!("端口 {} 已被 PID {} 占用，尝试终止进程...", PORT, pid);
        match kill_process_on_port(PORT) {
            Ok(killed_pid) => info!("成功终止进程 PID: {}", killed_pid),
            Err(e) => {
                error!("终止进程失败: {}", e);
                info!("继续尝试启动服务...");
            }
        }

        // 等待端口释放
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
    }

    info!("正在启动 HTTP 服务...");
    let server = http_server::start_server(PORT);

    tokio::select! {
        result = server => {
            match result {
                Ok(_) => info!("服务正常关闭"),
                Err(e) => error!("服务异常: {}", e),
            }
        }
        _ = shutdown_signal() => {
            info!("收到关闭信号，正在停止服务...");
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("无法监听 Ctrl+C 信号");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("无法监听终止信号")
            .recv()
            .await;
    };

    #[cfg(unix)]
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    #[cfg(windows)]
    ctrl_c.await;
}
