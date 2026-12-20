use std::sync::Arc;
use std::time::Duration;

use k8s_openapi::api::apps::v1::DeploymentSpec;
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::Container;
use k8s_openapi::api::core::v1::PodSpec;
use k8s_openapi::api::core::v1::PodTemplateSpec;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelector;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use kube::Resource;
use kube::ResourceExt;
use kube::runtime::controller::Action;

use crate::resources::Application;


pub struct Context {
    pub client: kube::Client
}

// shared state handed to every reconcile call
impl Context {
    pub fn new(client: kube::Client) -> Self {
        Self { client }
    }
}

fn make_deployment(app: &Application) -> Deployment {
    let name = app.name_any();
    let mut labels = std::collections::BTreeMap::new();
    labels.insert("app".to_string(), name.clone());

    let owner = app
        .controller_owner_ref(&())
        .expect("Application from apiserver always has a uid");

    Deployment {
        metadata: ObjectMeta {
            name: Some(name.clone()),
            namespace: app.namespace(),
            labels: Some(labels.clone()),
            owner_references: Some(vec![owner]),
            ..Default::default()
        },
        spec: DeploymentSpec {
            replicas: Some(app.spec.replicas),
            selector: LabelSelector {
                match_labels: Some(labels.clone()),
                ..Default::default()
            },
            template: PodTemplateSpec {
                metadata: Some(ObjectMeta {
                    labels: Some(labels.clone()),
                    ..Default::default()
                }),
                spec: Some(PodSpec {
                    containers: vec![Container {
                        name: name.clone(),
                        image: Some(app.spec.image.clone()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
            },
            ..Default::default()
        },
        ..Default::default()
    }
}

fn needs_update(current: &Deployment, desired: &Deployment) -> bool {
    current.spec.replicas != desired.spec.replicas
        || first_container_image(&current.spec) != first_container_image(&desired.spec)
}

fn first_container_image(spec: &DeploymentSpec) -> Option<&String> {
    spec.template.spec.as_ref()?.containers.first()?.image.as_ref()
}

pub async fn reconcile(app: Arc<Application>, ctx: Arc<Context>) -> Result<Action, kube::Error> {
    let namespace = app.namespace().expect("Application is namespaced");
    let name = app.name_any();

    // calculate desired Deployment
    let desired = make_deployment(&app);
    // get current Deployment
    let deployments: kube::Api<Deployment> = kube::Api::namespaced(ctx.client.clone(), &namespace);

    match deployments.get_opt(&name).await? {
        Option::None => {
            println!("creating Deployment {namespace}/{name}");
            deployments
                .create(&kube::api::PostParams::default(), &desired)
                .await?;
        }
        Option::Some(current) => {
            if needs_update(&current, &desired) {
                println!("updating Deployment {namespace}/{name}");
                let mut desired = desired;
                desired.metadata.resource_version = current.metadata.resource_version.clone();
                deployments
                    .replace(&name, &kube::api::PostParams::default(), &desired)
                    .await?;
            }
        }
    }

    // safety net: periodically heal drift if the Deployment itself.
    Result::Ok(kube::runtime::controller::Action::requeue(
        std::time::Duration::from_secs(60)
    ))
}

// called when a reconsile returns Err: log and retry on a fixed backoff
pub fn error_policy(app: Arc<Application>, error: &kube::Error, _ctx: Arc<Context>) -> Action {
    println!("reconsile failed for {}: {error}", app.name_any());
    Action::requeue(Duration::from_secs(5))
}
