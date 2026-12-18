// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 终端编码与删除键的显示文本，供设置页与连接页共用。
//!
//! 这些文本是编码/控制序列的固定名称，不随语言包变化。

use oxideterm_settings::{TerminalBackspaceSequence, TerminalDeleteSequence, TerminalEncoding};

pub fn terminal_encoding_label(encoding: TerminalEncoding) -> String {
    match encoding {
        TerminalEncoding::Utf8 => "UTF-8",
        TerminalEncoding::Gbk => "GBK",
        TerminalEncoding::Gb18030 => "GB18030",
        TerminalEncoding::Big5 => "Big5",
        TerminalEncoding::ShiftJis => "Shift_JIS",
        TerminalEncoding::EucJp => "EUC-JP",
        TerminalEncoding::EucKr => "EUC-KR",
        TerminalEncoding::Windows1252 => "Windows-1252",
    }
    .to_string()
}

pub fn terminal_backspace_sequence_label(sequence: TerminalBackspaceSequence) -> &'static str {
    match sequence {
        TerminalBackspaceSequence::Delete => "DEL (0x7F)",
        TerminalBackspaceSequence::ControlH => "Ctrl+H (0x08)",
    }
}

pub fn terminal_delete_sequence_label(sequence: TerminalDeleteSequence) -> &'static str {
    match sequence {
        TerminalDeleteSequence::Csi3Tilde => "CSI 3~",
        TerminalDeleteSequence::Delete => "DEL (0x7F)",
        TerminalDeleteSequence::ControlH => "Ctrl+H (0x08)",
    }
}
