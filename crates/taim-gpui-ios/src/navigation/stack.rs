//! 单个 Tab 的导航栈：栈底是 Tab 的根页面，压栈进入二级页面。

/// `R` 是路由类型；栈非空，且首元素固定为根页面。
#[derive(Clone, Debug)]
pub struct NavigationStack<R> {
    routes: Vec<R>,
}

impl<R> NavigationStack<R> {
    pub fn new(root: R) -> Self {
        Self { routes: vec![root] }
    }

    /// 压入二级页面。
    ///
    /// 阶段 6 接入详情页后才会有真实入口压栈；当前只有测试使用。
    #[allow(dead_code)]
    pub fn push(&mut self, route: R) {
        self.routes.push(route);
    }

    /// 弹出栈顶；根页面不会被弹出，返回 `None` 表示已在根部。
    pub fn pop(&mut self) -> Option<R> {
        (self.routes.len() > 1).then(|| self.routes.pop()).flatten()
    }

    pub fn top(&self) -> &R {
        self.routes.last().expect("导航栈始终至少包含根页面")
    }

    /// 栈深：根页面为 1。返回手势只在大于 1 时认领。
    pub fn depth(&self) -> usize {
        self.routes.len()
    }

    /// 当前只有测试使用；渲染侧统一用 `depth() > 1` 判断是否认领返回手势。
    #[allow(dead_code)]
    pub fn is_root(&self) -> bool {
        self.routes.len() == 1
    }

    /// 由深到浅遍历，供渲染时叠加页面。
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &R> {
        self.routes.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 根页面不可弹出：根部必须把返回手势交还系统，因此 `pop` 不能把栈清空。
    #[test]
    fn pop_stops_at_the_root_route() {
        let mut stack = NavigationStack::new("catalog");
        assert!(stack.is_root());
        assert_eq!(stack.pop(), None);
        assert_eq!(stack.depth(), 1);
        assert_eq!(*stack.top(), "catalog");

        stack.push("form");
        assert_eq!(stack.depth(), 2);
        assert!(!stack.is_root());
        assert_eq!(stack.pop(), Some("form"));
        assert!(stack.is_root());
    }

    /// 多个二级页面按后进先出顺序出栈，栈顶始终是最新压入的路由。
    #[test]
    fn nested_routes_pop_in_reverse_order() {
        let mut stack = NavigationStack::new(0);
        stack.push(1);
        stack.push(2);
        assert_eq!(*stack.top(), 2);
        assert_eq!(stack.iter().copied().collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(stack.pop(), Some(2));
        assert_eq!(stack.pop(), Some(1));
        assert_eq!(stack.pop(), None);
    }
}
