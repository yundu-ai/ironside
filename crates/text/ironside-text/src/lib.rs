//! Ironside 文本系统
//!
//! 排版、字体回退、文本测量、编辑模型。

/// 文本样式
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub font_size: f32,
    pub font_family: String,
    pub color: Color,
    pub font_weight: FontWeight,
    pub text_align: TextAlign,
    pub line_height: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            font_family: "sans-serif".to_string(),
            color: Color::rgb(0, 0, 0),
            font_weight: FontWeight::Normal,
            text_align: TextAlign::Left,
            line_height: 1.5,
        }
    }
}

/// 文本对齐方式
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

/// 文本测量结果
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
}

/// 文本编辑模型
#[derive(Debug, Clone)]
pub struct TextEditor {
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub cursor_position: usize,
}

impl TextEditor {
    /// 创建新的文本编辑器
    pub fn new() -> Self {
        Self {
            text: String::new(),
            selection_start: 0,
            selection_end: 0,
            cursor_position: 0,
        }
    }

    /// 插入文本
    pub fn insert(&mut self, text: &str) {
        let pos = self.cursor_position.min(self.text.len());
        self.text.insert_str(pos, text);
        self.cursor_position += text.len();
        self.selection_start = self.cursor_position;
        self.selection_end = self.cursor_position;
    }

    /// 删除文本
    pub fn delete(&mut self) {
        if self.selection_start != self.selection_end {
            self.text
                .replace_range(self.selection_start..self.selection_end, "");
            self.cursor_position = self.selection_start;
            self.selection_end = self.selection_start;
        } else if self.cursor_position > 0 {
            self.text.remove(self.cursor_position - 1);
            self.cursor_position -= 1;
        }
    }
}

impl Default for TextEditor {
    fn default() -> Self {
        Self::new()
    }
}

use ironside_style::Color;
use ironside_style::FontWeight;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_editor_insert() {
        let mut editor = TextEditor::new();
        editor.insert("Hello");
        assert_eq!(editor.text, "Hello");
        assert_eq!(editor.cursor_position, 5);
    }

    #[test]
    fn test_text_editor_delete() {
        let mut editor = TextEditor::new();
        editor.insert("Hello");
        editor.delete();
        assert_eq!(editor.text, "Hell");
    }
}
