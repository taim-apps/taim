// 桌面端为 Windows GUI 子系统进程；缺少该标记时 Windows 会启动控制台宿主，关闭控制台也会终止 Taim。
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    oxideterm_gpui_app::run_desktop();
}
