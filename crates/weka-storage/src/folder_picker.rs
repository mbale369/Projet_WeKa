//! Native "choose a folder" window through the desktop portal (no extra package).
use futures_util::StreamExt;
use std::{collections::HashMap, path::PathBuf, time::Duration};
use weka_core::{Error, Result};
use zbus::{OwnedObjectPath, OwnedVariant, Variant};

fn unavailable(_: zbus::Error) -> Error {
    Error::new("picker_unavailable", "Desktop folder window unavailable")
}
/// `None` when the person closes the window without choosing.
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let connection = zbus::Connection::session().await.map_err(unavailable)?;
        let sender = connection
            .unique_name()
            .map(|n| n.trim_start_matches(':').replace('.', "_"))
            .ok_or_else(|| Error::new("picker_unavailable", "Session bus name missing"))?;
        let token = format!("weka{}", weka_core::id().replace('-', ""));
        // Subscribe before asking: the answer could otherwise be missed.
        let request = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            format!("/org/freedesktop/portal/desktop/request/{sender}/{token}"),
            "org.freedesktop.portal.Request",
        )
        .await
        .map_err(unavailable)?;
        let mut answers = request
            .receive_signal("Response")
            .await
            .map_err(unavailable)?;
        let chooser = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.FileChooser",
        )
        .await
        .map_err(unavailable)?;
        let options = HashMap::from([
            ("handle_token", Variant::from(token.as_str())),
            ("directory", Variant::from(true)),
            ("modal", Variant::from(true)),
        ]);
        let _: OwnedObjectPath = chooser
            .call("OpenFile", &("", title, options))
            .await
            .map_err(unavailable)?;
        let answer = tokio::time::timeout(Duration::from_secs(600), answers.next())
            .await
            .map_err(|_| Error::new("picker_unavailable", "Folder window left open too long"))?
            .ok_or_else(|| Error::new("picker_unavailable", "Folder window closed abruptly"))?;
        let (code, results): (u32, HashMap<String, OwnedVariant>) =
            answer.body().deserialize().map_err(unavailable)?;
        if code != 0 {
            return Ok(None);
        }
        chosen(&results).map(Some)
    })
}
/// An accepted window without a readable folder is an error, not a cancellation.
fn chosen(results: &HashMap<String, OwnedVariant>) -> Result<PathBuf> {
    let uris = results
        .get("uris")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .unwrap_or_default();
    let uri = uris
        .first()
        .ok_or_else(|| Error::new("picker_unavailable", "Folder window gave no folder"))?;
    local_path(uri)
}
fn local_path(uri: &str) -> Result<PathBuf> {
    let invalid = || Error::new("unsafe_path", "Only a local folder can be chosen");
    let encoded = uri.strip_prefix("file://").ok_or_else(invalid)?.as_bytes();
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut index = 0;
    while index < encoded.len() {
        if encoded[index] == b'%' {
            let pair = encoded.get(index + 1..index + 3).ok_or_else(invalid)?;
            let text = std::str::from_utf8(pair).map_err(|_| invalid())?;
            bytes.push(u8::from_str_radix(text, 16).map_err(|_| invalid())?);
            index += 3;
        } else {
            bytes.push(encoded[index]);
            index += 1;
        }
    }
    let path = PathBuf::from(String::from_utf8(bytes).map_err(|_| invalid())?);
    if !path.is_absolute() {
        return Err(invalid());
    }
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portal_answer_is_read_and_an_empty_one_is_an_error() {
        let uris = Variant::from(vec!["file:///home/a/Projet%201"]);
        let answer = HashMap::from([("uris".to_owned(), OwnedVariant::try_from(uris).unwrap())]);
        assert_eq!(chosen(&answer).unwrap(), PathBuf::from("/home/a/Projet 1"));
        assert!(chosen(&HashMap::new()).is_err());
    }
    #[test]
    fn folder_uris_are_decoded_and_remote_ones_refused() {
        let path = local_path("file:///home/a/Mes%20projets/%C3%A9t%C3%A9").unwrap();
        assert_eq!(path.to_str().unwrap(), "/home/a/Mes projets/été");
        for uri in [
            "sftp://host/x",
            "file://host/x",
            "file:///a%2",
            "file:///%zz",
        ] {
            assert!(local_path(uri).is_err(), "{uri}");
        }
    }
}
