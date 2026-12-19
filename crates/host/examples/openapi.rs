//! Writes the Host's OpenAPI document to the given path, and its input limits to `limits.json` beside it; run
//! through `pnpm api:gen`.

fn main() {
    let path = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: openapi <output.json>"),
    );
    let json = host::openapi()
        .to_pretty_json()
        .expect("OpenAPI serializes");
    std::fs::write(&path, json + "\n").expect("write OpenAPI");
    let limits = serde_json::to_string_pretty(&host::limits()).expect("limits serialize");
    std::fs::write(path.with_file_name("limits.json"), limits + "\n").expect("write limits");
}
