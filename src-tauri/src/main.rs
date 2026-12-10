// 发布版不要多开一个黑色的命令行窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mylibrary_lib::run();
}
