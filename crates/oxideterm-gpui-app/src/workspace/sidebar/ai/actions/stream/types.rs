pub(in crate::workspace) struct AiStreamDelivery {
    pub(in crate::workspace) generation: u64,
    pub(in crate::workspace) conversation_id: String,
    pub(in crate::workspace) assistant_id: String,
    pub(in crate::workspace) event: AiStreamDeliveryEvent,
}

pub(in crate::workspace) type AiStreamDeliverySender =
    crate::workspace::delivery::ActiveDeliverySender<AiStreamDelivery>;

pub(in crate::workspace) struct AiCompactionDelivery {
    pub(in crate::workspace) generation: u64,
    pub(in crate::workspace) kind: AiCompactionDeliveryKind,
    pub(in crate::workspace) conversation_id: String,
    pub(in crate::workspace) base_ids: Vec<String>,
    pub(in crate::workspace) plan: Option<AiCompactionPlan>,
    pub(in crate::workspace) summary: String,
    /// 失败时携带原始错误串，由工作区侧判定类别。
    ///
    /// 压缩工作流过去只关心「成功还是失败」，错误类别在跨越工作边界时被压成布尔值，
    /// 会话失效因此既看不到真实原因也等不到登录引导。
    pub(in crate::workspace) failure: Option<String>,
    pub(in crate::workspace) resume_after: Option<AiPendingChatStream>,
    pub(in crate::workspace) silent: bool,
}

pub(in crate::workspace) type AiCompactionDeliverySender =
    crate::workspace::delivery::ActiveDeliverySender<AiCompactionDelivery>;

pub(in crate::workspace) enum AiCompactionDeliveryKind {
    Compact,
    Summary,
}
