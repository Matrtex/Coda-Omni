// 打开调用独占工作区。发布前归本次 JS 调用，发布后归票据，最后一个在途引用释放后回收。
use super::*;
use crate::runtime::owned_dir::OwnedDir;

pub(crate) struct Workspace(OwnedDir);

impl std::ops::Deref for Workspace {
    type Target = OwnedDir;
    fn deref(&self) -> &OwnedDir {
        &self.0
    }
}

impl Workspace {
    pub(super) fn new(root: PathBuf) -> Result<Arc<Self>, Error> {
        Ok(Arc::new(Self(OwnedDir::new(&root).map_err(|_| invalid())?)))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.0.keep = native_addon::release_stream(&self.path).is_err();
    }
}

pub(crate) struct Opened {
    pub(super) state: Arc<SandboxState>,
    pub(super) module: String,
    pub(super) id: String,
    pub(super) work: Arc<Workspace>,
    pub(super) transferred: bool,
    pub(super) trial: bool,
}

impl Opened {
    fn close(
        &mut self,
    ) -> impl std::future::Future<Output = Result<Value, Error>> + Send + 'static {
        self.transferred = true;
        let args = json!({"method":"stream_close","moduleId":self.module,
            "params":{"streamId":self.id},"timeoutMs":2000});
        native_addon::handle_native_call(
            self.state.clone(),
            args,
            None,
            Some(self.work.clone()),
            false,
        )
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if !self.transferred {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(self.close());
            }
        }
    }
}

pub(crate) fn module_id(args: &Value) -> Result<&str, Error> {
    args["moduleId"]
        .as_str()
        .filter(|s| {
            !s.trim().is_empty()
                && s.len() <= 128
                && !matches!(*s, "." | "..")
                && !s.contains(['/', '\\', ':'])
                && !s.chars().any(char::is_control)
        })
        .ok_or(("invalid-arg", "原生模块标识无效".into()))
}

fn stream_id(value: &Value) -> Result<&str, Error> {
    value
        .as_str()
        .filter(|id| {
            (1..=96).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        .ok_or_else(invalid)
}

pub(crate) async fn dispatch(
    state: Arc<SandboxState>,
    args: Value,
    cancel: Option<Arc<CallCancel>>,
) -> Result<Value, Error> {
    let module = module_id(&args)?.to_owned();
    let method = args["method"].as_str().ok_or_else(invalid)?;
    if method.trim() != method {
        return Err(invalid());
    }
    if !matches!(
        method,
        "stream_open" | "stream_close" | "stream_fetch_segment"
    ) {
        return native_addon::handle_native_call(state, args, cancel, None, false).await;
    }
    let token = cancel.ok_or_else(invalid)?;
    let params = &args["params"];
    if method == "stream_close" {
        stream_id(&params["streamId"])?;
        let opened = {
            let mut pending = token.pending.lock().map_err(|_| invalid())?;
            if pending
                .as_ref()
                .is_some_and(|p| p.id != params["streamId"] || p.module != module)
            {
                return Err(invalid());
            }
            pending.take()
        };
        return match opened {
            Some(mut owned) => owned.close().await,
            None => Ok(json!({"ok":true})),
        };
    }
    if method != "stream_open"
        || !params["song"].is_object()
        || !params["quality"].is_string()
        || token.pending.lock().map_err(|_| invalid())?.is_some()
    {
        return Err(invalid());
    }
    let store = state.media_blobs.as_ref().ok_or_else(invalid)?;
    let work = Workspace::new(store.stream_root().map_err(|_| invalid())?)?;
    let result = native_addon::handle_native_call(
        state.clone(),
        args,
        Some(token.clone()),
        Some(work.clone()),
        false,
    )
    .await?;
    if result["ok"] == true {
        let id = stream_id(&result["streamId"])?.to_owned();
        let opened = Opened {
            state: state.clone(),
            id: id.clone(),
            module,
            work: work.clone(),
            transferred: false,
            trial: result["isTrial"] == true,
        };
        directory(&work.path, &id)?;
        if store
            .streams
            .tickets
            .lock()
            .map_err(|_| invalid())?
            .values()
            .filter_map(Weak::upgrade)
            .any(|other| other.state.plugin_id == state.plugin_id && other.id == id)
        {
            return Err(invalid());
        }
        let mut pending = token.pending.lock().map_err(|_| invalid())?;
        if pending.is_some() || token.is_cancelled() {
            return Err(invalid());
        }
        *pending = Some(opened);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_identifiers_are_strict() {
        for id in [
            json!(null),
            json!(12),
            json!(".."),
            json!("a/b"),
            json!("x".repeat(97)),
        ] {
            assert!(stream_id(&id).is_err());
        }
        for bad in [
            json!(".."),
            json!("x/y"),
            json!("x\\y"),
            json!(123),
            json!("字".repeat(43)),
            json!("a:b"),
        ] {
            assert!(module_id(&json!({"moduleId":bad})).is_err());
        }
        assert_eq!(module_id(&json!({"moduleId":"core"})).unwrap(), "core");
    }
}
