pub const TOOL_PAGE: &str = "https://github.com/DanysysTeam/PS-SFTA";
const EXTENSIONS: &str = "__EXTENSIONS__";

pub fn command(extensions: &[&str]) -> String {
    let list: Vec<String> = extensions.iter().map(|e| format!("'.{e}'")).collect();
    include_str!("bulk.txt").replace(EXTENSIONS, &list.join(","))
}
