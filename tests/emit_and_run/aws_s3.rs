//! aws-sdk-s3 over the runtime's own client (`runtime/gems/aws_sdk_s3/`, `lower::aws_s3`).

use super::aws_s3_app::{SCRIPT, app};

#[test]
fn an_apps_s3_calls_answer_as_the_gems() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// An operation or an option the client lacks is an error, not an object stored without it.
#[test]
fn what_the_client_lacks_is_reported() {
    let refused = |body: &str| app().write("app/models/odd.rb", &format!("class Odd\n  def go\n    client = Aws::S3::Client.new(region: \"x\")\n    {body}\n  end\nend\n")).check_errors();
    let has = |body: &str, text: &str| {
        let errors = refused(body);
        assert!(errors.iter().any(|e| e.contains(text)), "{body}: {errors:#?}");
    };
    has("client.create_multipart_upload(bucket: \"b\", key: \"k\")", "create_multipart_upload lacks a shared runtime");
    has("client.put_object(bucket: \"b\", key: \"k\", body: \"\", sse_customer_key: \"s\")", "`put_object` with `sse_customer_key:` is not modeled");
    has("Aws::S3::Client.new(region: \"x\", profile: \"p\")", "`new` with `profile:` is not modeled");
    assert_eq!(refused("client.put_object(bucket: \"b\", key: \"k\", body: \"\", acl: \"private\")"), Vec::<String>::new());
}

#[test]
fn a_strict_target_reports_the_client() {
    let (_, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("aws-sdk-s3")), "{errors:#?}");
}
