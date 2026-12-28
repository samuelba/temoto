//! Prints which app is in front whenever that changes.

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().init();
    let mut focused = temoto_system::focused::follow();
    loop {
        println!("{:?}", *focused.borrow_and_update());
        if focused.changed().await.is_err() {
            return;
        }
    }
}
