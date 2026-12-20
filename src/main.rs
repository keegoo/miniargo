use std::sync::Arc;

use futures::StreamExt;
use kube::ResourceExt;
use miniargo::{controller, resources::Application};


#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = connect_to_kubernetes().await?;
    let context = Arc::new(controller::Context::new(client.clone()));

    let applications = kube::Api::<Application>::all(client.clone());

    let controller_stream = kube::runtime::Controller::new(
        applications,
        kube::runtime::watcher::Config::default()
    )
    .run(controller::reconcile, controller::error_policy, context)
    .for_each(|result| async move {
        match result {
            Ok((app, action)) => println!("reconciled {} (action: {action:?}", app.name_any()),
            Err(error) => println!("reconcile error: {error}")
        }
    });

    println!("controller is running");
    tokio::select! {
        _ = controller_stream => (),
        _ = tokio::signal::ctrl_c() => println!("shutting down")
    }

    Ok(())
}

async fn connect_to_kubernetes() -> Result<kube::Client, Box<dyn std::error::Error>> {
    println!("loading Kubernetes configuration");
    let config = kube::Config::infer().await?;

    println!("connecting to Kubernetes API server");
    let client = kube::Client::try_from(config)?;

    let version = client.apiserver_version().await?;

    println!(
        "connected to Kubernetes API server (git_version = {})",
        version.git_version
    );

    Ok(client)
}
