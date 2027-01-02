use quote::quote;

use super::expand;

#[test]
fn expands_nested_layout_flags_and_int_f32_coercion() {
    let out = expand(quote! {
        <Col surface p={20} gap={12}>
            <Row items-center gap={8.0}>
                <Text title_md>"Hello"</Text>
                <Spacer />
            </Row>
        </Col>
    });
    let s = out.to_string();
    assert!(!s.contains("compile_error"), "unexpected error: {s}");
    assert!(s.contains("ergonomics :: col"));
    assert!(s.contains("ergonomics :: row"));
    assert!(s.contains("StyledNode :: surface"));
    assert!(s.contains("StyledNode :: items_center"));
    assert!(s.contains("as f32"));
    assert!(s.contains("spacer ()"));
}

#[test]
fn flattens_fragments_and_skips_comments() {
    let out = expand(quote! {
        <Col>
            <!-- "header comment" -->
            <>
                <Text>"A"</Text>
                <Text>"B"</Text>
            </>
        </Col>
    });
    let s = out.to_string();
    assert!(!s.contains("compile_error"), "unexpected error: {s}");
    assert!(s.contains("\"A\""));
    assert!(s.contains("\"B\""));
    assert!(!s.contains("WidgetNode :: container"));
}

#[test]
fn expands_interpolated_text_and_raw_text() {
    let out = expand(quote! {
        <Text>"Count: " {n} " items"</Text>
    });
    let s = out.to_string();
    assert!(!s.contains("compile_error"), "unexpected error: {s}");
    assert!(s.contains(":: std :: format !"));
    assert!(s.contains("Count: {} items"));

    let raw = expand(quote! { <Text>Hello   World</Text> });
    let rs = raw.to_string();
    assert!(!rs.contains("compile_error"), "unexpected error: {rs}");
    assert!(rs.contains("Hello World"));
}

#[test]
fn expands_custom_component_struct_with_key_and_children() {
    let out = expand(quote! {
        <UserCard key="card-1" title="Ada" active>
            <Text>"Bio"</Text>
        </UserCard>
    });
    let s = out.to_string();
    assert!(!s.contains("compile_error"), "unexpected error: {s}");
    assert!(s.contains("keyed_component"));
    assert!(s.contains("UserCard"));
    assert!(s.contains("title : \"Ada\""));
    assert!(s.contains("active : true"));
    assert!(s.contains("children :"));
}

#[test]
fn reports_unknown_lowercase_tag_and_unknown_attr() {
    let bad_tag = expand(quote! { <bogus /> }).to_string();
    assert!(bad_tag.contains("compile_error"));
    assert!(bad_tag.contains("unknown `rsx!` element `<bogus>`"));

    let bad_attr = expand(quote! { <Text bogus_prop={1}>"Hi"</Text> }).to_string();
    assert!(bad_attr.contains("compile_error"));
    assert!(bad_attr.contains("unknown `rsx!` attribute `bogus_prop`"));
}

#[test]
fn merges_click_and_focusable_into_single_interactive_wrapper() {
    let out = expand(quote! {
        <Row focusable on_click={handler}>
            <Text>"Tap"</Text>
        </Row>
    });
    let s = out.to_string();
    assert!(!s.contains("compile_error"), "unexpected error: {s}");
    assert_eq!(s.matches("Interactive :: new").count(), 1);
    assert!(s.contains("cursor_pointer"));
    assert!(s.contains(". focusable (true)"));
    assert!(s.contains(". on_click (handler)"));
}
