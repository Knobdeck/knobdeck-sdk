//! Port of the JS persistent example: button, toggle, hold, slider, query-backed
//! inputs and a background ticker. Run `knobdeck-plugin dev` from a crate using it.

use knobdeck_sdk::input::{self, InputExt};
use knobdeck_sdk::protocol::events;
use knobdeck_sdk::{companion, json, Action, Plugin, Visual};
use std::time::Duration;

fn main() {
    Plugin::new("example-rust", "Example Rust")
        .version("1.0.0")
        .author("KnobDeck")
        .description("Reference plugin in Rust.")
        .companion("demo", "Demo companion", "https://github.com/Knobdeck/knobdeck-sdk")
        .action(
            Action::button("ping", "Ping (log)")
                .inputs(vec![input::text("message", "Message").placeholder("hello")])
                .on_press(|ctx| {
                    ctx.log(format!("ping instance={} inputs={}", ctx.instance_id, ctx.inputs));
                    println!("stray stdout write"); // lands in the log, not the protocol stream
                    Ok(())
                }),
        )
        .action(
            Action::toggle("mute", "Demo Mute (fan-out)")
                .state("unmuted", "Unmuted", "🔊")
                .state("muted", "Muted", "🔇")
                .on_press(|ctx| {
                    ctx.fan_out(if ctx.state.as_deref() == Some("muted") { "unmuted" } else { "muted" });
                    Ok(())
                }),
        )
        .action(
            Action::hold("ptt", "Push-to-talk")
                .released("Idle", "○")
                .held("Holding", "●")
                .on_hold_start(|ctx| Ok(ctx.set_state("held")))
                .on_hold_end(|ctx| Ok(ctx.set_state("released"))),
        )
        .action(
            Action::slider("volume", "Volume", 0.0, 100.0).unit("%").initial("50").on_adjust(|ctx| {
                let v = ctx.value.unwrap_or(50.0 + ctx.delta.unwrap_or(0.0)).clamp(0.0, 100.0);
                ctx.set_state(v);
                Ok(())
            }),
        )
        .action(
            // A hardware dial: turns count up and down by their ticks, a press resets. No right
            // handler on `dial-left-only`, to check that a turn without a handler does nothing.
            Action::dial("counter", "Counter Dial")
                .initial("0")
                .on_left(|ctx| {
                    let n: i64 = ctx.state.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
                    ctx.set_state(n - ctx.ticks.unwrap_or(1) as i64);
                    Ok(())
                })
                .on_right(|ctx| {
                    let n: i64 = ctx.state.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0);
                    ctx.set_state(n + ctx.ticks.unwrap_or(1) as i64);
                    Ok(())
                })
                .on_press(|ctx| Ok(ctx.set_state(0))),
        )
        // A slider with its derived dial: the dial's turns run the slider's `on_adjust` as +/- ticks.
        .slider_and_dial(
            Action::slider("level", "Level", 0.0, 100.0).initial("10").on_adjust(|ctx| {
                let now: f64 = ctx.state.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                ctx.fan_out(ctx.value.unwrap_or(now + ctx.delta.unwrap_or(0.0)).clamp(0.0, 100.0));
                Ok(())
            }),
            |d| d.on_press(|ctx| Ok(ctx.fan_out(0))),
        )
        .action(Action::dial("left-only", "Left Only Dial").initial("0").on_left(|ctx| Ok(ctx.set_state(ctx.ticks.unwrap_or(1)))))
        .action(
            // Targeted fan-out: sliders on the same device follow each other; the
            // step size is a per-instance setting, so it doesn't decide who syncs.
            Action::slider("device-volume", "Device Volume", 0.0, 100.0)
                .inputs(vec![input::text("device", "Device"), input::text("step", "Step")])
                .on_adjust(|ctx| {
                    ctx.fan_out_by(&["device"], ctx.value.unwrap_or(0.0));
                    Ok(())
                }),
        )
        .action(
            Action::button("pick", "Query demo").inputs(vec![
                input::query_select("group", "Group", "groups", &[]),
                input::query_select("item", "Item", "items", &["group"]),
            ]).on_press(|ctx| ctx.fail("demo error")),
        )
        .action(
            Action::button("expire", "Expire token (setup demo)")
                .on_press(|ctx| Ok(ctx.mark_setup_required("demo token expired"))),
        )
        .action(
            Action::button("companion-status", "Companion status (companion demo)")
                .on_press(|ctx| Ok(ctx.companion_status("demo", false, Some("demo app closed".into())))),
        )
        .action(Action::button("toast", "Toast (notify demo)").on_press(|ctx| ctx.toast("Hello from the demo")))
        .action(Action::button("where", "Host info (app_state demo)").on_press(|ctx| {
            // Needs a KnobDeck with `app_state`; an older one returns an error, shown on the button.
            let st = ctx.app_state()?;
            ctx.set_visual(Visual::new().label(format!("{} {}", st.os, st.host_version)));
            Ok(())
        }))
        .action(Action::button("open-overlay", "Open overlay (open_overlay demo)").on_press(|ctx| {
            let opened = ctx.open_overlay(Some("default"))?;
            ctx.set_label(if opened { "opened" } else { "already open" });
            Ok(())
        }))
        .action(Action::button("companion", "Companion (hub demo)").on_press(|ctx| {
            // The companion's answer: its result, or its error on the button.
            let answer = companion::request(None, "say", json!({"text": "hi"}))?;
            let v = companion::check(answer)?;
            ctx.set_label(v.to_string());
            Ok(())
        }))
        // Host events (a KnobDeck with the `events` feature sends these), and companions.
        .subscribe(&[events::OVERLAY_OPENED, events::OVERLAY_CLOSED])
        .companions()
        .on_event(|ev, rt| {
            match companion::parse(ev) {
                Some(companion::Update::Connected(link)) => rt.log(format!("companion {} connected", link.app)),
                _ => rt.log(format!("event {} {}", ev.name, ev.payload)),
            }
            Ok(())
        })
        .signal(
            knobdeck_sdk::SignalDecl::choice("files.extension", "File type", &[("pdf", "PDF"), ("png", "PNG")]).multi(),
        )
        .on_signal_demand(|wanted, rt| {
            // A real plugin starts or stops its watcher here; the demo reports once.
            if wanted.iter().any(|w| w == "files.extension") {
                rt.signal("files.extension", json!(["pdf"]));
            } else {
                rt.clear_signal("files.extension");
            }
        })
        .query("groups", |_| Ok(json!([{"value": "fruit", "label": "Fruit"}, {"value": "veg", "label": "Veg"}])))
        .query("items", |ctx| {
            Ok(match ctx.input_str("group").as_str() {
                "fruit" => json!(["apple", "pear"]),
                _ => json!(["carrot", "pea"]),
            })
        })
        .on_ready(|rt| {
            let rt = rt.clone();
            std::thread::spawn(move || {
                let mut n = 0;
                loop {
                    n += 1;
                    rt.notify_visual("ping", Visual::new().label(format!("tick {n}")));
                    std::thread::sleep(Duration::from_secs(3));
                }
            });
            Ok(())
        })
        .on_shutdown(|rt| {
            let _ = std::fs::write(rt.data_dir().join("shutdown.txt"), "bye");
        })
        .run()
}
