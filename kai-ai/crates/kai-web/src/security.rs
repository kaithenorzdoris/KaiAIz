use axum::{
    body::Body,
    http::{HeaderName, HeaderValue},
    response::Response,
};
use tower_http::set_header::SetResponseHeaderLayer;

pub type HeaderLayer = SetResponseHeaderLayer<fn(&Response<Body>) -> Option<HeaderValue>>;

pub fn security_headers() -> HeaderLayer {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static("content-security-policy"),
        |_response: &Response<Body>| {
            Some(HeaderValue::from_static(
                "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; connect-src 'self'",
            ))
        },
    )
}

pub fn nosniff_header() -> HeaderLayer {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static("x-content-type-options"),
        |_response: &Response<Body>| Some(HeaderValue::from_static("nosniff")),
    )
}

pub fn frame_options_header() -> HeaderLayer {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static("x-frame-options"),
        |_response: &Response<Body>| Some(HeaderValue::from_static("DENY")),
    )
}

pub fn referrer_policy_header() -> HeaderLayer {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static("referrer-policy"),
        |_response: &Response<Body>| {
            Some(HeaderValue::from_static("strict-origin-when-cross-origin"))
        },
    )
}

pub fn permissions_policy_header() -> HeaderLayer {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static("permissions-policy"),
        |_response: &Response<Body>| {
            Some(HeaderValue::from_static(
                "geolocation=(), microphone=(), camera=()",
            ))
        },
    )
}
