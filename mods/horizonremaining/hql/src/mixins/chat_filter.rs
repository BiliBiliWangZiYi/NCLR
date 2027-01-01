// What a message must hold to show: what the player searches for, else what HQL's tab is about.
fn hql_chat_filter(query: Option<&str>) -> Option<&str> {
    query.or(::hql::chat_filter())
}