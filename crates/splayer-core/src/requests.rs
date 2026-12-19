//! 选曲和加载分开编号。宿主将请求随回调原样传回，避免按曲目 ID 误认重复项。
const SKIP_DELAY_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    selection: u64,
    attempt: u64,
}

impl Request {
    pub fn selection(self) -> u64 {
        self.selection
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// 解析器已找到未尝试过的下一个来源。
    Alternative,
    /// 播放中的远端地址失效，允许重新解析一次。
    Expired,
    /// 本地文件不可用或所有候选来源均失败。
    Exhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    Ignore,
    Load(Request),
    WaitUntil(u64),
    Stop,
}

#[derive(Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Loading,
    Ready,
    Waiting(u64),
}

#[derive(Default)]
pub struct Requests {
    selection: u64,
    attempt: u64,
    phase: Phase,
    refreshed: bool,
    failures: usize,
}

impl Requests {
    /// 每次选择队列项都换号，即使选中的是同一个文件。
    pub fn select(&mut self) -> Request {
        self.selection += 1;
        self.attempt = 0;
        self.refreshed = false;
        self.phase = Phase::Loading;
        self.request()
    }

    fn request(&self) -> Request {
        Request {
            selection: self.selection,
            attempt: self.attempt,
        }
    }

    /// 只有返回 true 时才能提交本次加载。宿主在确认之前不得启动音频。
    pub fn loaded(&mut self, request: Request) -> bool {
        if request != self.request() || self.phase != Phase::Loading {
            return false;
        }
        self.phase = Phase::Ready;
        self.failures = 0;
        true
    }

    pub fn ended(&mut self, request: Request) -> bool {
        if request != self.request() || self.phase != Phase::Ready {
            return false;
        }
        self.phase = Phase::Idle;
        true
    }

    pub fn failed(
        &mut self,
        request: Request,
        failure: Failure,
        queue_len: usize,
        now_ms: u64,
    ) -> Recovery {
        if request != self.request() || !matches!(self.phase, Phase::Loading | Phase::Ready) {
            return Recovery::Ignore;
        }
        let retry = match failure {
            Failure::Alternative => true,
            Failure::Expired if !self.refreshed => {
                self.refreshed = true;
                true
            }
            _ => false,
        };
        if retry {
            self.attempt += 1;
            self.phase = Phase::Loading;
            return Recovery::Load(self.request());
        }
        self.failures += 1;
        if self.failures >= queue_len.min(5) {
            self.stop();
            return Recovery::Stop;
        }
        let deadline = now_ms.saturating_add(SKIP_DELAY_MS);
        self.phase = Phase::Waiting(deadline);
        Recovery::WaitUntil(deadline)
    }

    /// 调度器按单调时间调用。等待期间手动切歌、停止或重复触发均不能推进新曲。
    pub fn skip_due(&mut self, request: Request, now_ms: u64) -> bool {
        if request != self.request() || !matches!(self.phase, Phase::Waiting(at) if now_ms >= at) {
            return false;
        }
        self.phase = Phase::Idle;
        true
    }

    pub fn stop(&mut self) {
        self.phase = Phase::Idle;
        self.failures = 0;
    }
}
