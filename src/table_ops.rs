use crate::markdown::{TableAlign, parse_table_cells_with_ranges};

#[derive(Debug, Clone)]
pub struct TableModel {
    pub col_count: usize,
    pub header_cells: Vec<String>,
    pub aligns: Vec<TableAlign>,
    pub data_rows: Vec<Vec<String>>,
}

fn parse_row(text: &str) -> Vec<String> {
    parse_table_cells_with_ranges(text)
        .into_iter()
        .map(|(cell, _)| cell)
        .collect()
}

fn parse_align_cell(cell: &str) -> TableAlign {
    let t = cell.trim();
    let starts = t.starts_with(':');
    let ends = t.ends_with(':');
    if starts && ends {
        TableAlign::Center
    } else if ends {
        TableAlign::Right
    } else {
        TableAlign::Left
    }
}

fn pad_cells(cells: &[String], count: usize) -> Vec<String> {
    let mut result = cells.to_vec();
    result.resize(count, String::new());
    result
}

pub(crate) fn cell_display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| {
            let code = ch as u32;
            if (0x1100..=0x115F).contains(&code)
                || (0x2E80..=0x33BF).contains(&code)
                || (0x3040..=0x9FFF).contains(&code)
                || (0xA000..=0xA4CF).contains(&code)
                || (0xAC00..=0xD7AF).contains(&code)
                || (0xF900..=0xFAFF).contains(&code)
                || (0xFE30..=0xFE6F).contains(&code)
                || (0xFF01..=0xFF60).contains(&code)
                || (0xFFE0..=0xFFE6).contains(&code)
                || (0x20000..=0x2FA1F).contains(&code)
            {
                2
            } else {
                1
            }
        })
        .sum()
}

fn pad_cell_to_width(cell: &str, width: usize) -> String {
    let padding = width.saturating_sub(cell_display_width(cell));
    if padding == 0 {
        cell.to_string()
    } else {
        format!("{cell}{}", " ".repeat(padding))
    }
}

fn table_column_widths(model: &TableModel, col_count: usize) -> Vec<usize> {
    let mut widths = vec![1; col_count];
    for (index, cell) in pad_cells(&model.header_cells, col_count).iter().enumerate() {
        widths[index] = widths[index].max(cell_display_width(cell));
    }
    for row in &model.data_rows {
        for (index, cell) in pad_cells(row, col_count).iter().enumerate() {
            widths[index] = widths[index].max(cell_display_width(cell));
        }
    }
    widths
}

pub fn parse_table_block(lines: &[String]) -> TableModel {
    if lines.is_empty() {
        return TableModel {
            col_count: 1,
            header_cells: vec![String::new()],
            aligns: vec![TableAlign::Left],
            data_rows: Vec::new(),
        };
    }

    let raw_header = parse_row(lines.first().map(|s| s.as_str()).unwrap_or(""));
    let raw_aligns: Vec<TableAlign> = if lines.len() > 1 {
        parse_row(&lines[1])
            .iter()
            .map(|c| parse_align_cell(c))
            .collect()
    } else {
        Vec::new()
    };
    let raw_rows: Vec<Vec<String>> = lines.iter().skip(2).map(|l| parse_row(l)).collect();

    let col_count = raw_header
        .len()
        .max(raw_aligns.len())
        .max(raw_rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);

    let header_cells = pad_cells(&raw_header, col_count);
    let aligns: Vec<TableAlign> = {
        let mut a = raw_aligns;
        a.resize(col_count, TableAlign::Left);
        a
    };
    let data_rows: Vec<Vec<String>> = raw_rows.iter().map(|r| pad_cells(r, col_count)).collect();

    TableModel {
        col_count,
        header_cells,
        aligns,
        data_rows,
    }
}

fn serialize_row(cells: &[String], widths: &[usize]) -> String {
    let padded = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| pad_cell_to_width(cell, widths.get(index).copied().unwrap_or(1)))
        .collect::<Vec<_>>();
    format!("| {} |", padded.join(" | "))
}

fn serialize_align_row(aligns: &[TableAlign], widths: &[usize]) -> String {
    let cells: Vec<String> = aligns
        .iter()
        .enumerate()
        .map(|(index, align)| {
            let width = widths.get(index).copied().unwrap_or(1);
            match align {
                TableAlign::Left => "-".repeat(width.max(3)),
                TableAlign::Center => {
                    let width = width.max(5);
                    format!(":{}:", "-".repeat(width - 2))
                }
                TableAlign::Right => {
                    let width = width.max(4);
                    format!("{}:", "-".repeat(width - 1))
                }
            }
        })
        .collect();
    format!("| {} |", cells.join(" | "))
}

pub fn serialize_table(model: &TableModel) -> Vec<String> {
    let col_count = model.col_count.max(model.header_cells.len()).max(1);
    let header = pad_cells(&model.header_cells, col_count);
    let mut aligns = model.aligns.clone();
    aligns.resize(col_count, TableAlign::Left);
    let widths = table_column_widths(model, col_count);

    serialize_table_with_widths(model, &header, &aligns, &widths)
}

pub fn format_table_source(lines: &[String]) -> Vec<String> {
    if lines.iter().any(|line| !line.starts_with('|')) {
        return lines.to_vec();
    }
    let model = parse_table_block(lines);
    let mut widths = table_column_widths(&model, model.col_count);
    for (width, align) in widths.iter_mut().zip(&model.aligns) {
        *width = (*width).max(match align {
            TableAlign::Left => 3,
            TableAlign::Center => 5,
            TableAlign::Right => 4,
        });
    }
    serialize_table_with_widths(&model, &model.header_cells, &model.aligns, &widths)
}

fn serialize_table_with_widths(
    model: &TableModel,
    header: &[String],
    aligns: &[TableAlign],
    widths: &[usize],
) -> Vec<String> {
    let col_count = widths.len();

    let mut result = vec![
        serialize_row(header, widths),
        serialize_align_row(aligns, widths),
    ];
    for row in &model.data_rows {
        result.push(serialize_row(&pad_cells(row, col_count), &widths));
    }
    result
}

#[cfg_attr(not(test), allow(dead_code))]
#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::TableAlign;

    fn lines(s: &[&str]) -> Vec<String> {
        s.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn test_parse_serialize_roundtrip() {
        let input = lines(&[
            "| Name | Age |",
            "| --- | --- |",
            "| Alice | 30 |",
            "| Bob | 25 |",
        ]);
        let model = parse_table_block(&input);
        assert_eq!(model.col_count, 2);
        assert_eq!(model.header_cells, vec!["Name", "Age"]);
        assert_eq!(model.data_rows.len(), 2);
        assert_eq!(model.data_rows[0], vec!["Alice", "30"]);

        let output = serialize_table(&model);
        assert_eq!(output.len(), 4);
        assert_eq!(output[0], "| Name  | Age |");
        assert_eq!(output[1], "| ----- | --- |");
    }

    #[test]
    fn test_serialize_table_pads_columns_to_max_width() {
        let input = lines(&["| Key | Longer value |", "| --- | ---: |", "| Value | x |"]);

        let output = serialize_table(&parse_table_block(&input));
        assert_eq!(output[0], "| Key   | Longer value |");
        assert_eq!(output[1], "| ----- | -----------: |");
        assert_eq!(output[2], "| Value | x            |");
    }

    #[test]
    fn test_alignment_parsing() {
        let input = lines(&["| L | C | R |", "| --- | :---: | ---: |", "| a | b | c |"]);
        let model = parse_table_block(&input);
        assert_eq!(
            model.aligns,
            vec![TableAlign::Left, TableAlign::Center, TableAlign::Right]
        );
    }
}
