use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tiny_http::{Header, Method, Request, Response, Server};

use crate::address_throttling::{CALLERS, Limiter};
use crate::clock_reader::now_ms;
use crate::history_reporter;
use crate::history_types::Range;
use crate::relay_orchestrator::{Watch, log};

const RECV_TIMEOUT: Duration = Duration::from_millis(250);
const HISTORY_PATH: &str = "/v1/history";
const INCIDENTS_PATH: &str = "/v1/incidents";
const TOTALS_PATH: &str = "/v1/totals";
const RANGE_PARAM: &str = "range=";
const CLIENT_HEADER: &str = "X-Clansocket-Client";

fn caller(peer: IpAddr, client: Option<&str>) -> IpAddr {
    if !peer.is_loopback() {
        return peer;
    }
    client
        .map(|value| value.split_once('/').map_or(value, |(network, _)| network))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(peer)
}

fn client_header(request: &Request) -> Option<&str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(CLIENT_HEADER))
        .map(|h| h.value.as_str())
}

type Answer = Response<std::io::Cursor<Vec<u8>>>;

fn with(response: Answer, name: &str, value: &str) -> Answer {
    if let Ok(header) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
        return response.with_header(header);
    }
    log("server", &format!("header {name} is invalid"));
    response
}

fn status(code: u16) -> Answer {
    Response::from_string("").with_status_code(code)
}

fn json<T: Serialize>(value: &T) -> Answer {
    match serde_json::to_string(value) {
        Ok(body) => with(
            Response::from_string(body),
            "Content-Type",
            "application/json",
        ),
        Err(_) => status(500),
    }
}

fn range_of(url: &str) -> Option<Range> {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(RANGE_PARAM))
        .map_or(Some(Range::Day), Range::parse)
}

fn answer(watch: &Watch, request: &Request) -> Answer {
    if *request.method() != Method::Get {
        return status(405);
    }
    let url = request.url();
    let path = url.split_once('?').map_or(url, |(p, _)| p);
    let Ok(facts) = watch.facts.lock().map(|f| f.clone()) else {
        return status(500);
    };
    let Ok(store) = watch.store.lock() else {
        return status(500);
    };
    match path {
        HISTORY_PATH => match range_of(url) {
            Some(range) => {
                let Ok(now) = now_ms() else {
                    return status(503);
                };
                let samples = store.samples(now - range.span_ms(), now);
                json(&history_reporter::history(&samples, range, now, facts))
            }
            None => status(400),
        },
        INCIDENTS_PATH => {
            let Ok(now) = now_ms() else {
                return status(503);
            };
            let samples = store.samples(now - Range::Quarter.span_ms(), now);
            let listed = store.incidents();
            json(&history_reporter::incidents(listed, &samples, now, facts))
        }
        TOTALS_PATH => match store.tally() {
            Some(tally) => json(&history_reporter::totals(tally, facts)),
            None => status(503),
        },
        _ => status(404),
    }
}

pub fn serve(server: &Server, watch: &Watch, stop: &AtomicBool) {
    let mut limiter = Limiter::new(CALLERS, Instant::now());
    while !stop.load(Ordering::Relaxed) {
        limiter.prune(Instant::now());
        let request = match server.recv_timeout(RECV_TIMEOUT) {
            Ok(Some(request)) => request,
            Ok(None) => continue,
            Err(err) => {
                log("server", &err.to_string());
                continue;
            }
        };
        let allowed = request.remote_addr().is_none_or(|addr| {
            limiter.allow(caller(addr.ip(), client_header(&request)), Instant::now())
        });
        let response = if allowed {
            answer(watch, &request)
        } else {
            status(429)
        };
        let response = with(response, "Access-Control-Allow-Origin", "*");
        let response = with(response, "Access-Control-Allow-Methods", "GET");
        let response = with(response, "Cache-Control", "no-store");
        let response = with(response, "X-Content-Type-Options", "nosniff");
        let _ = request.respond(response);
    }
}

#[cfg(test)]
#[path = "../tests/history.test.rs"]
mod tests;
