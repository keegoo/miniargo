use kube::core::CustomResourceExt;
use miniargo::resources::Application;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let crd = Application::crd();
    let yaml = serde_saphyr::to_string(&crd)?;

    std::fs::create_dir_all("crd")?;
    std::fs::write("crd/application.yaml", yaml)?;

    println!("wrote crd/application.yaml");
    Ok(())
}
