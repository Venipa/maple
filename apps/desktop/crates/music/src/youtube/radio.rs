//! A track's station, in the order YouTube ranks it and as far as YouTube goes on serving it.
//! `ytmusic::track_radio` asks for the first panel alone, and the continuation that keeps a
//! station running past it is only in the raw answer, so the request is made here.

use anyhow::Result;
use serde_json::{Value, json};
use ytmusic::nav::Nav as _;
use ytmusic::{Client, YtMusic, parse};

use crate::youtube::wire;
use crate::{Mix, Stretch};

/// The station YouTube Music opens when a track is played on its own: the seed first, then what
/// YouTube's automix picks after it. With `from` it is the next stretch instead, which arrives
/// under a different renderer key. The seed goes with the continuation either way, since on its
/// own the token answers with most of the panel before it again. So does the `mix`, for the same
/// reason.
pub(crate) async fn station(
    api: &YtMusic,
    video_id: &str,
    mix: Option<&Mix>,
    from: Option<&str>,
) -> Result<Stretch> {
    let key = match from {
        Some(_) => "playlistPanelContinuation",
        None => "playlistPanelRenderer",
    };
    let response = api
        .execute("next", Client::Music, request(video_id, mix, from))
        .await?;
    Ok(Stretch {
        mixes: mixes(&response),
        ..panel(&response, key)
    })
}

/// The `next` request for the station seeded by `video_id`, in the `mix` chosen, at its start or at
/// a continuation.
fn request(video_id: &str, mix: Option<&Mix>, continuation: Option<&str>) -> Value {
    let mut body = json!({
        "videoId": video_id,
        "playlistId": format!("RDAMVM{video_id}"),
        "enablePersistentPlaylistPanel": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
    });
    if let Some(mix) = mix {
        body["playlistId"] = json!(mix.playlist);
        body["params"] = json!(mix.params);
    }
    if let Some(continuation) = continuation {
        body["continuation"] = json!(continuation);
    }
    body
}

/// The tracks of the first panel under `key`, and the continuation that follows them. A panel
/// with no radio continuation is the end of the station.
fn panel(response: &Value, key: &str) -> Stretch {
    let Some(panel) = parse::find_renderers(response, key).into_iter().next() else {
        return Stretch::default();
    };
    let tracks = panel
        .items(&["contents"])
        .iter()
        .filter_map(parse::panel_track)
        .enumerate()
        .map(|(index, track)| wire::track(track, index as u32))
        .collect();
    let next = panel
        .items(&["continuations"])
        .iter()
        .find_map(|item| item.str_at(&["nextRadioContinuationData", "continuation"]))
        .map(str::to_string);
    Stretch {
        tracks,
        next,
        ..Default::default()
    }
}

/// The mixes on the chips above the panel, in their order. A chip that asks for no station is
/// left out.
fn mixes(response: &Value) -> Vec<Mix> {
    parse::find_renderer(response, "chipCloudRenderer")
        .map_or(&[] as &[Value], |cloud| cloud.items(&["chips"]))
        .iter()
        .filter_map(|chip| {
            let chip = chip.at(&["chipCloudChipRenderer"])?;
            let watch = chip.at(&[
                "navigationEndpoint",
                "queueUpdateCommand",
                "fetchContentsCommand",
                "watchEndpoint",
            ])?;
            Some(Mix {
                title: chip.run_text(&["text"])?,
                playlist: watch.str_at(&["playlistId"])?.to_owned(),
                params: watch.str_at(&["params"])?.to_owned(),
                default: chip.at(&["isSelected"]).and_then(Value::as_bool) == Some(true),
            })
        })
        .collect()
}
