use crate::{Assign, Block, Index, LValue, LocalRw, RValue, RcLocal, Statement, Table, Traverse};

/// Rebuild table literals that were lowered to `local t = {}` followed by
/// contiguous field assignments.
///
/// This pass deliberately only consumes assignments before the first non-field
/// statement, so the table has no opportunity to be read or aliased before the
/// folded writes.
pub fn rebuild_table_literals(block: &mut Block) -> bool {
    let usage = crate::inline_temps::collect_usage(block);
    let single_write = usage.iter().filter(|(_, usage)| usage.writes == 1)
        .map(|(local, _)| local.clone()).collect();
    let captured = usage.iter()
        .filter(|(_, usage)| usage.captured)
        .map(|(local, _)| local.clone())
        .collect::<rustc_hash::FxHashSet<_>>();
    rebuild_with_captured(block, &captured, &single_write)
}

pub(crate) fn rebuild_with_captured(
    block: &mut Block,
    captured: &rustc_hash::FxHashSet<RcLocal>,
    single_write: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let nested_changed = rebuild_nested_blocks(block, captured, single_write);
    let sunk_changed = sink_total_table_declarations(block, captured);
    let regions_changed = sink_private_constructor_regions(block, captured);
    let drained_changed = extract_drained_constructor_fields(block);
    let folded = rebuild_current_block(block, captured, single_write);
    nil_unread_placeholders(block, captured) | folded | sunk_changed | regions_changed | drained_changed | nested_changed
}

/// A template's loader value need not appear in source when every path fills
/// the slot before observation, rehash or GC can turn a nil-valued key dead.
fn nil_unread_placeholders(block: &mut Block, captured: &rustc_hash::FxHashSet<RcLocal>) -> bool {
    let mut changed = false;
    for index in 0..block.0.len() {
        let Some(object) = table_constructor_local(&block.0[index]) else { continue; };
        if captured.contains(&object) { continue; }
        let (prefix, rest) = block.0.split_at_mut(index + 1);
        let table = prefix[index].as_assign_mut().unwrap().right[0].as_table_mut().unwrap();
        // Keep a DUPTABLE on recompilation: NEWTABLE nil nodes can be reused
        // by the later constructor fields before the proved store is reached.
        if !matches!(table.2, crate::TableShape::Template { .. }) || table.0.len() > 32
            || !table.0.iter().all(|(key, _)| matches!(key,
                Some(RValue::Literal(crate::Literal::String(name))) if crate::formatter::Formatter::<String>::is_valid_name(name)))
            // DUPTABLE can preload literal values before earlier effectful
            // fields run. An earlier collection can kill this nil key, or a
            // different nil key whose later refill rehashes this slot.
            || !table.0.iter().all(|(_, value)| cannot_collect(value))
        { continue; }
        for field in 0..table.0.len() {
            if matches!(table.0[field].1, RValue::Literal(crate::Literal::Number(0.0)))
                && first_private_store(rest, &object, table.0[field].0.as_ref().unwrap(), table, &mut 256, 0) == Ok(true)
            {
                table.0[field].1 = crate::Literal::Nil.into();
                changed = true;
            }
        }
    }
    changed
}

fn cannot_collect(value: &RValue) -> bool {
    let summary = crate::effects::summarize(value, &|_| false);
    !summary.exhausted && summary.effects.is_total_pure()
        && !summary.effects.contains(crate::effects::Effects::ALLOCATION)
}

fn first_private_store(
    statements: &[Statement], object: &RcLocal, key: &RValue, table: &Table,
    budget: &mut usize, depth: usize,
) -> Result<bool, ()> {
    if depth > 16 { return Err(()); }
    for statement in statements {
        if *budget == 0 { return Err(()); }
        *budget -= 1;
        if let Statement::If(branch) = statement {
            if !cannot_collect(&branch.condition)
                || branch.condition.any_local_read(&mut |read| read == object) { return Err(()); }
            let yes = first_private_store(&branch.then_block.lock(), object, key, table, budget, depth + 1)?;
            let no = first_private_store(&branch.else_block.lock(), object, key, table, budget, depth + 1)?;
            if yes && no { return Ok(true); }
            continue;
        }
        if let Some((written_key, value)) = statement.as_assign()
            .and_then(|assign| field_assignment_parts(assign, object))
        {
            if !cannot_collect(value) || value.any_local_read(&mut |read| read == object) { return Err(()); }
            if crate::same_table_key(written_key, key) { return Ok(true); }
            // Only an existing template key can change without a possible rehash.
            if !table.0.iter().any(|(listed, _)| listed.as_ref().is_some_and(|listed| crate::same_table_key(listed, written_key))) {
                return Err(());
            }
        } else if !match statement {
            Statement::Assign(assign) => assign.left.iter().all(|value| matches!(value, LValue::Local(_)))
                && assign.right.iter().all(cannot_collect),
            Statement::Comment(_) | Statement::Empty(_) => true,
            _ => false,
        }
            || statement.any_local_read(&mut |read| read == object)
            || statement.any_local_write(&mut |written| written == object)
        {
            return Err(());
        }
    }
    Ok(false)
}

/// Merge repeated string or boolean keys when their layout permits it
/// ([`mergeable_key`]). A later entry for a key already listed takes the
/// first entry's place when that entry is a literal and nothing between them
/// could observe the move: a DUPTABLE
/// placeholder filled by a store whose key was still a temp when it was
/// folded (`{ Velocity = 0, SmoothTime = smoothTime, Velocity = velocity }`).
pub(crate) fn merge_repeated_keys(block: &mut Block) -> bool {
    let mut changed = false;
    for statement in &mut block.0 {
        for value in statement.rvalues_mut() {
            changed |= merge_repeated_keys_in_value(value);
        }
        changed |= match statement {
            Statement::If(branch) => {
                merge_repeated_keys(&mut branch.then_block.lock()) | merge_repeated_keys(&mut branch.else_block.lock())
            }
            Statement::While(node) => merge_repeated_keys(&mut node.block.lock()),
            Statement::Repeat(node) => merge_repeated_keys(&mut node.block.lock()),
            Statement::NumericFor(node) => merge_repeated_keys(&mut node.block.lock()),
            Statement::GenericFor(node) => merge_repeated_keys(&mut node.block.lock()),
            _ => false,
        };
    }
    changed
}

fn merge_repeated_keys_in_value(value: &mut RValue) -> bool {
    let mut changed = match value {
        RValue::Table(table) => merge_repeated_keys_in(table),
        RValue::Closure(closure) => return merge_repeated_keys(&mut closure.function.lock().body),
        _ => false,
    };
    for child in value.rvalues_mut() {
        changed |= merge_repeated_keys_in_value(child);
    }
    changed
}

/// Only string/boolean keys have no aliases among differently spelled literal
/// or implicit array keys. Numeric/vector keys can alias signed zeros or array
/// entries; nil/NaN keys can raise before the later value is evaluated. Keep
/// those entries in place unless a separate runtime-slot proof is available.
fn mergeable_key(key: &RValue) -> bool {
    matches!(key, RValue::Literal(crate::Literal::String(_) | crate::Literal::Boolean(_)))
}

fn merge_repeated_keys_in(table: &mut Table) -> bool {
    // Avoid building an index for the common tiny constructor.
    if table.0.len() < 16 {
        return merge_repeated_keys_scanning(table);
    }
    merge_repeated_keys_indexed(table, literal_fingerprint)
}

/// The index slot of a [`mergeable_key`] literal; a hit is confirmed against
/// the key itself.
fn literal_fingerprint(literal: &crate::Literal) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = rustc_hash::FxHasher::default();
    match literal {
        crate::Literal::String(value) => value.hash(&mut hash),
        crate::Literal::Boolean(value) => value.hash(&mut hash),
        other => unreachable!("only string and boolean keys merge, not {other:?}"),
    }
    hash.finish()
}

fn merge_repeated_keys_indexed(
    table: &mut Table,
    fingerprint: impl Fn(&crate::Literal) -> u64,
) -> bool {
    let mut first_by_hash: rustc_hash::FxHashMap<u64, Vec<usize>> = Default::default();
    let mut removed = vec![false; table.0.len()];
    let mut changed = false;
    // A surviving entry can only change from literal to nonliteral. Thus the
    // latest barrier of each kind never retreats, even when an earlier value
    // is replaced; a suffix/range scan is unnecessary.
    let mut last_nonliteral: Option<usize> = None;
    let mut last_nonread: Option<usize> = None;
    for later in 0..table.0.len() {
        let first = match &table.0[later].0 {
            Some(key @ RValue::Literal(literal)) if mergeable_key(key) => {
                let candidates = first_by_hash.entry(fingerprint(literal)).or_default();
                let first = candidates.iter().copied().find(|&first| {
                    #[cfg(test)]
                    tests::MERGE_KEY_COMPARISONS.with(|count| count.set(count.get() + 1));
                    table.0[first].0.as_ref() == Some(key)
                });
                if first.is_none() { candidates.push(later); }
                first
            }
            _ => None,
        };
        let reads_only = matches!(table.0[later].1, RValue::Local(_) | RValue::Literal(_));
        let barrier = if reads_only { last_nonread } else { last_nonliteral };
        let movable = first.is_some_and(|first| {
            matches!(table.0[first].1, RValue::Literal(_))
                && crate::table_replaces_entry(table, first, &table.0[later].1)
                && barrier.is_none_or(|barrier| barrier <= first)
        });
        let position = if let (Some(first), true) = (first, movable) {
            table.0[first].1 = std::mem::replace(&mut table.0[later].1, crate::Literal::Nil.into());
            removed[later] = true;
            changed = true;
            first
        } else {
            later
        };
        let (key, value) = &table.0[position];
        let total_key = key.as_ref().is_none_or(|key| {
            matches!(key, RValue::Literal(_)) && crate::is_total_table_key(key)
        });
        if !total_key || !matches!(value, RValue::Literal(_)) {
            last_nonliteral = Some(last_nonliteral.map_or(position, |old| old.max(position)));
        }
        if !total_key || !matches!(value, RValue::Literal(_) | RValue::Local(_)) {
            last_nonread = Some(last_nonread.map_or(position, |old| old.max(position)));
        }
    }
    if changed {
        let mut removed = removed.into_iter();
        table.0.retain(|_| !removed.next().expect("one marker per stable entry"));
    }
    changed
}

fn merge_repeated_keys_scanning(table: &mut Table) -> bool {
    let mut changed = false;
    let mut later = 1;
    while later < table.0.len() {
        let first = match &table.0[later].0 {
            Some(key @ RValue::Literal(_)) if mergeable_key(key) => table.0[..later].iter().position(|(existing, _)| existing.as_ref() == Some(key)),
            _ => None,
        };
        // Moving the value ahead crosses the entries between: literals, or
        // local reads when the value is one too (reads do not interfere).
        let moved_reads_only = matches!(table.0[later].1, RValue::Local(_) | RValue::Literal(_));
        let movable = first.is_some_and(|first| {
            matches!(table.0[first].1, RValue::Literal(_))
                && crate::table_replaces_entry(table, first, &table.0[later].1)
                && table.0[first + 1..later].iter().all(|(key, value)| {
                    key.as_ref().is_none_or(|key| matches!(key, RValue::Literal(_)) && crate::is_total_table_key(key))
                        && (matches!(value, RValue::Literal(_)) || (moved_reads_only && matches!(value, RValue::Local(_))))
                })
        });
        if let (Some(first), true) = (first, movable) {
            let (_, value) = table.0.remove(later);
            table.0[first].1 = value;
            changed = true;
            continue;
        }
        later += 1;
    }
    changed
}

fn rebuild_nested_blocks(block: &mut Block, captured: &rustc_hash::FxHashSet<RcLocal>, single_write: &rustc_hash::FxHashSet<RcLocal>) -> bool {
    let mut changed = false;
    for statement in &mut block.0 {
        changed |= rebuild_nested_in_statement(statement, captured, single_write);
    }
    changed
}

fn rebuild_nested_in_statement(
    statement: &mut Statement,
    captured: &rustc_hash::FxHashSet<RcLocal>,
    single_write: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let closures_changed = rebuild_closures_in_statement(statement, captured, single_write);
    let blocks_changed = match statement {
        Statement::If(r#if) => {
            rebuild_with_captured(&mut r#if.then_block.lock(), captured, single_write)
                | rebuild_with_captured(&mut r#if.else_block.lock(), captured, single_write)
        }
        Statement::While(r#while) => rebuild_with_captured(&mut r#while.block.lock(), captured, single_write),
        Statement::Repeat(repeat) => rebuild_with_captured(&mut repeat.block.lock(), captured, single_write),
        Statement::NumericFor(numeric_for) => {
            rebuild_with_captured(&mut numeric_for.block.lock(), captured, single_write)
        }
        Statement::GenericFor(generic_for) => {
            rebuild_with_captured(&mut generic_for.block.lock(), captured, single_write)
        }
        _ => false,
    };
    closures_changed | blocks_changed
}

fn rebuild_closures_in_statement(
    statement: &mut Statement,
    captured: &rustc_hash::FxHashSet<RcLocal>,
    single_write: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let mut functions = Vec::new();
    statement.post_traverse_rvalues(&mut |rvalue| -> Option<()> {
        if let RValue::Closure(closure) = rvalue {
            functions.push(closure.function.clone());
        }
        None
    });
    functions.into_iter().fold(false, |changed, function| {
        rebuild_with_captured(&mut function.lock().body, captured, single_write) | changed
    })
}

fn rebuild_current_block(block: &mut Block, captured: &rustc_hash::FxHashSet<RcLocal>, single_write: &rustc_hash::FxHashSet<RcLocal>) -> bool {
    // Keep a compacted prefix and consume the untouched suffix in source order.
    // Accepted stores become empty slots; each surviving statement moves at
    // most once, instead of shifting the suffix after every field assignment.
    let mut read = 0;
    let mut write = 0;
    let mut changed = false;
    while read < block.0.len() {
        if read != write {
            debug_assert!(matches!(block.0[write], Statement::Empty(_)));
            block.0.swap(write, read);
        }
        let index = write;
        write += 1;
        read += 1;
        if read == block.0.len() { break; }
        let Some(object_local) = table_constructor_local(&block.0[index]) else {
            continue;
        };

        let initial_len = block.0[index]
            .as_assign()
            .and_then(|assign| assign.right[0].as_table())
            .map(|table| table.0.len())
            .unwrap_or(0);
        // A fresh single-write declaration cannot already be reachable through
        // a closure. Contiguous stores keep it private until their first escape:
        // every key/value below is checked for a read or capture of this object.
        // Later closure captures do not retroactively observe initialization.
        let private = !captured.contains(&object_local)
            || (single_write.contains(&object_local)
                && !observed_before(&block.0[..index], &object_local, &mut 8192, 0));
        if private && captured.contains(&object_local) && initial_len == 0
            && lone_callback_field(&block.0[read..], &object_local)
        {
            // A one-field wrapper around a callback adds nesting without
            // grouping a registry. Retain the readable statement layout.
            continue;
        }
        if !private { continue; }
        let (prefix, remaining) = block.0.split_at_mut(read);
        let table = prefix[index].as_assign_mut().unwrap().right[0]
            .as_table_mut().unwrap();
        let mut array_len = table.0.iter().filter(|(key, _)| key.is_none()).count();
        let mut entries = PlaceholderEntries::new(table);
        let mut listed = None;
        let mut appended_slot_keys = false;
        for position in 0..remaining.len() {
            let (statement, rest) = remaining[position..].split_first_mut().unwrap();
            if let Statement::SetList(set_list) = statement {
                if let Some(entries) = entries.take() { entries.finish(table); }
                if !can_append_set_list_at(table, array_len, set_list, &object_local) {
                    break;
                }
                let Statement::SetList(set_list) = std::mem::replace(statement, crate::Empty {}.into()) else {
                    unreachable!()
                };
                array_len += set_list.values.len() + usize::from(set_list.tail.is_some());
                table.0.extend(
                    set_list
                        .values
                        .into_iter()
                        .map(|value| (None, single_value(value))),
                );
                if let Some(tail) = set_list.tail {
                    table.0.push((None, tail));
                }
                changed = true;
                read += 1;
                continue;
            }
            let Some((key, value)) = statement
                .as_assign()
                .and_then(|assign| field_assignment_parts(assign, &object_local))
            else {
                break;
            };
            if table
                    .0
                    .last()
                    .is_some_and(|(key, value)| key.is_none() && expands(value))
                || !can_fold_table_field_assignment(key, value, &object_local)
            {
                break;
            }
            if !matches!(key, RValue::Literal(crate::Literal::String(_))) {
                if let Some(entries) = entries.take() { entries.finish(table); }
            }
            let placement = match &entries {
                Some(entries) => entries.placement(table, key),
                None => placement(table, initial_len, key,
                    listed.get_or_insert_with(|| crate::ListedKeys::new(table)), appended_slot_keys),
            };
            let mut placement = match placement {
                Some(placement) => placement,
                // Luau emits SETLIST for a constructor's list items only: a
                // store before one was an entry of the constructor itself,
                // listed key included (`{[0] = nil, [-0] = v, item}`).
                None if set_list_follows(rest, &object_local) => {
                    appended_slot_keys = true;
                    Placement::Append
                }
                None => break,
            };
            if !keeps_template_layout(table, placement, key, value) {
                // A constructor may repeat a nil key: retain the later store
                // when replacing the earlier one would change collision history.
                if !set_list_follows(rest, &object_local) || !crate::table_takes_another_key(table, key) { break; }
                appended_slot_keys = true;
                placement = Placement::Append;
            }

            let field_assign = std::mem::replace(statement, crate::Empty {}.into()).into_assign().unwrap();
            let (key, value) = field_assignment_key_value(field_assign);
            match &mut entries {
                Some(entries) => entries.insert(table, placement, key, value),
                None => insert_table_entry(table, placement, key, value, listed.as_mut().unwrap()),
            }
            changed = true;
            read += 1;
        }
        if let Some(entries) = entries { entries.finish(table); }
    }
    block.0.truncate(write);
    changed
}

/// A list store whose index skips far past the array its constructor fills:
/// Luau writes a constructor's list items in batches that continue each
/// other from index 1, so only a hand-made chunk leaves a gap. A short gap
/// still prints as `nil` items (the VM sizes the array part to the store's
/// last index); past [`MAX_LIST_GAP`] slots no stores fill, no bounded
/// constructor stands for it.
pub const LIST_INDEX_GAP: &str = "a SETLIST index far past the array its constructor fills";

/// Per-slot source writes cannot reproduce an unknown bulk array resize.
pub const OPEN_LIST_TAIL: &str = "an open SETLIST without a proved native constructor";

/// The most `nil` items a hand-made list store's gap may print as.
const MAX_LIST_GAP: usize = 255;

/// The slots a constructor allocates for list items no pass could fold into
/// it (a branch or a call came first): Luau sizes the array part from the
/// list items, and list items keep their place in it, first under `next`.
/// `nil` items hold the slots until the list's own stores fill them. Runs
/// once, on the finished tree, every closure included. Also preserves an
/// underfilled hash allocation. Refuses an unrepresentable allocation or
/// ([`LIST_INDEX_GAP`]) a store that skips past the slots the stores fill.
pub fn reserve_unfolded_table_slots(block: &mut Block) -> Result<(), &'static str> {
    // Leave an unfinished constructor intact for the bounded snapshot recovery.
    if block.0.iter().any(|statement| matches!(statement, Statement::SetList(list) if list.tail.is_some())) {
        return Err(OPEN_LIST_TAIL);
    }
    unfold_store_sized_fields(block);
    for index in 0..block.0.len() {
        let (head, rest) = block.0.split_at_mut(index + 1);
        // The constructor the compiler sizes from the stores keeps no padding.
        let mut sized = false;
        if let Some(object) = table_constructor_local(&head[index])
            && let Statement::Assign(assign) = &mut head[index]
            && let RValue::Table(table) = &mut assign.right[0]
        {
            sized = sized_by_stores(table, rest, &object);
            if !sized {
                reserve_allocation_slots(table)?;
            }
            reserve_list_slots(table, rest, &object)?;
        }
        let statement = &mut block.0[index];
        let mut nested = Ok(());
        statement.traverse_rvalues(&mut |value| {
            if nested.is_ok() {
                nested = match value {
                    RValue::Closure(closure) => reserve_unfolded_table_slots(&mut closure.function.lock().body),
                    // The first table is the constructor itself.
                    RValue::Table(_) if std::mem::take(&mut sized) => Ok(()),
                    RValue::Table(table) => reserve_allocation_slots(table),
                    _ => Ok(()),
                };
            }
        });
        nested?;
        match statement {
            Statement::If(node) => {
                reserve_unfolded_table_slots(&mut node.then_block.lock())?;
                reserve_unfolded_table_slots(&mut node.else_block.lock())?;
            }
            Statement::While(node) => reserve_unfolded_table_slots(&mut node.block.lock())?,
            Statement::Repeat(node) => reserve_unfolded_table_slots(&mut node.block.lock())?,
            Statement::NumericFor(node) => reserve_unfolded_table_slots(&mut node.block.lock())?,
            Statement::GenericFor(node) => reserve_unfolded_table_slots(&mut node.block.lock())?,
            _ => {}
        }
    }
    Ok(())
}

/// A constructor holding named fields of a table its later stores also
/// fill, smaller than the allocation those stores size (`local M = { A =
/// function() end }; function M.B() end ...`): as stores again, right after
/// `local M = {}`, the fields let Luau size the table from all of them, as
/// the source did; kept, the constructor needs `nil` fields to hold the
/// allocation ([`Table::hash_padding`]).
fn unfold_store_sized_fields(block: &mut Block) {
    let mut index = 0;
    while index < block.0.len() {
        if let Some(object) = table_constructor_local(&block.0[index])
            && let Statement::Assign(assign) = &block.0[index]
            && let RValue::Table(table) = &assign.right[0]
            && let crate::TableShape::NewTable { hash, array } = table.2
            && table.0.len().next_power_of_two() != hash as usize
            && let Some(name) = object.0.0.lock().0.clone()
            && let Some(fields) = table.0.iter().map(|(key, value)| match key {
                // Moved past the declaration, a value would read the new
                // local where it read another `name`.
                Some(RValue::Literal(crate::Literal::String(field)))
                    if crate::formatter::Formatter::<String>::is_valid_name(field) && !mentions(value, &name) =>
                {
                    Some(field.clone())
                }
                _ => None,
            }).collect::<Option<rustc_hash::FxHashSet<_>>>()
        {
            let mut prediction = ArrayPrediction { object: &object, size: 0, loops: Default::default(), fields };
            prediction.block(&block.0[index + 1..]);
            if prediction.size == array && prediction.fields.len().next_power_of_two() == hash as usize {
                let Statement::Assign(assign) = &mut block.0[index] else { unreachable!() };
                let RValue::Table(table) = &mut assign.right[0] else { unreachable!() };
                let stores: Vec<Statement> = std::mem::take(&mut table.0)
                    .into_iter()
                    .map(|(key, value)| Assign::new(vec![Index::new(object.clone().into(), key.unwrap()).into()], vec![value]).into())
                    .collect();
                let after = index + 1;
                index += stores.len();
                block.0.splice(after..after, stores);
            }
        }
        index += 1;
    }
}

/// Whether `value` prints `name` as a word.
fn mentions(value: &RValue, name: &str) -> bool {
    let text = value.to_string();
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    text.match_indices(name).any(|(at, _)| !word(text[..at].chars().next_back()) && !word(text[at + name.len()..].chars().next()))
}

/// An array allocation no `nil` items spell ([`create_large_allocations`]).
pub const LARGE_ALLOCATION: &str = "a NEWTABLE array allocation without enough reproducible constructor items";

/// `table.create(n)` for an empty constructor whose array part is past what
/// `nil` items may spell: Luau allocates the same table (`lua_createtable(L,
/// n, 0)`). Only where `table` is the builtin library: the chunk never
/// assigns it and has a fixed environment. The hash part of an empty
/// constructor is not kept elsewhere either ([`Table::hash_padding`]).
pub fn create_large_allocations(block: &mut Block) {
    for index in 0..block.0.len() {
        // A constructor its stores size keeps `{}`.
        let (head, rest) = block.0.split_at(index + 1);
        let mut sized = table_constructor_local(&head[index]).is_some_and(|object| {
            matches!(&head[index], Statement::Assign(assign)
                if matches!(&assign.right[0], RValue::Table(table) if sized_by_stores(table, rest, &object)))
        });
        let statement = &mut block.0[index];
        statement.traverse_rvalues(&mut |value| match value {
            RValue::Closure(closure) => create_large_allocations(&mut closure.function.lock().body),
            RValue::Table(_) if std::mem::take(&mut sized) => {}
            RValue::Table(table)
                if table.0.is_empty()
                    && matches!(table.2, crate::TableShape::NewTable { array, .. }
                        if array as usize > crate::table::MAX_ALLOCATION_PADDING) =>
            {
                let crate::TableShape::NewTable { array, .. } = table.2 else { unreachable!() };
                let create = Index::new(
                    crate::Global::new(b"table".to_vec()).into(),
                    crate::Literal::String(b"create".to_vec()).into(),
                );
                *value = crate::Call::new(create.into(), vec![crate::Literal::Number(f64::from(array)).into()]).into();
            }
            _ => {}
        });
        match statement {
            Statement::If(node) => {
                create_large_allocations(&mut node.then_block.lock());
                create_large_allocations(&mut node.else_block.lock());
            }
            Statement::While(node) => create_large_allocations(&mut node.block.lock()),
            Statement::Repeat(node) => create_large_allocations(&mut node.block.lock()),
            Statement::NumericFor(node) => create_large_allocations(&mut node.block.lock()),
            Statement::GenericFor(node) => create_large_allocations(&mut node.block.lock()),
            _ => {}
        }
    }
}

/// Late recovery for effectful prefix fields. The pipeline's final local and
/// register checks also cover these introduced bindings; no cleanup may move them.
// shortcut: bound recovery to 64 regions with 32 fields; expand with headroom and motion controls.
pub fn snapshot_open_list_constructors(block: &mut Block) -> Option<crate::local_producers::Pass> {
    let inventory = crate::lower_conditionals::prepare_local_rewrite(block, |block|
        block.0.iter().any(|statement| matches!(statement, Statement::SetList(list) if list.tail.is_some()))
    ).ok()??;
    let mut state = OpenListSnapshots { safety: crate::deinline_safety::CaptureSafety::captures(block),
        inventory, visited: Default::default(), regions: 0,
        pass: crate::local_producers::Pass { pass: "table_open_list_snapshots",
            rewrite_model: "private-prefix-snapshots-v1", introduced_locals: 0, ledger: Default::default() } };
    state.block(block, None);
    (state.regions > 0).then_some(state.pass)
}

struct OpenListSnapshots {
    safety: crate::deinline_safety::CaptureSafety,
    inventory: crate::lower_conditionals::RewriteInventory,
    visited: rustc_hash::FxHashSet<usize>,
    regions: usize,
    pass: crate::local_producers::Pass,
}

impl OpenListSnapshots {
    fn can_snapshot_key(&self, key: &RValue, value: &RValue, function: Option<usize>) -> bool {
        // shortcut: ambiguous capture contexts stay refused until read timing is proved for every occurrence.
        !matches!(key, RValue::Local(local) if self.inventory.captured.contains(&local.stable_id())
            && !crate::is_total_pure(value) && !self.safety.register_of(local, function)
            && !self.safety.upvalue_of(local, function))
    }

    fn snapshots(&mut self, fields: &mut [(Option<RValue>, RValue)], function: Option<usize>) -> Vec<Statement> {
        let mut prefix = Vec::new();
        for (key, value) in fields {
            // An owning register key is read by SETTABLE after the value callback.
            let key_last = matches!(key, Some(RValue::Local(local))
                if self.inventory.captured.contains(&local.stable_id())
                    && !crate::is_total_pure(value) && self.safety.register_of(local, function));
            let mut values = [(key.as_mut(), "constructorKey"), (Some(value), "constructorValue")];
            if key_last { values.swap(0, 1); }
            for (value, name) in values {
                let Some(value) = value else { continue; };
                if matches!(value, RValue::Literal(_)) { continue; }
                let local = crate::rehoist_constants::unique_local(name, &mut self.inventory.reserved);
                let mut declaration = Assign::new(vec![local.clone().into()],
                    vec![std::mem::replace(value, local.clone().into())]);
                declaration.prefix = true;
                prefix.push(declaration.into());
                self.pass.introduced_locals += 1;
                self.pass.ledger.record(&local, crate::local_producers::Role::ConstructorInitializerSnapshot);
            }
        }
        prefix
    }

    fn value(&mut self, value: &mut RValue) {
        if let RValue::Closure(closure) = value {
            let function = (&*closure.function.0 as *const _) as usize;
            if self.visited.insert(function) {
                self.block(&mut closure.function.lock().body, Some(function));
            }
        } else {
            value.visit_rvalues_mut(&mut |child| { self.value(child); true });
        }
    }

    fn block(&mut self, block: &mut Block, function: Option<usize>) {
        for statement in &mut block.0 {
            if let Statement::Assign(assign) = statement {
                for left in &mut assign.left {
                    if let LValue::Index(index) = left {
                        self.value(&mut index.left);
                        self.value(&mut index.right);
                    }
                }
            }
            statement.visit_rvalues_mut(&mut |value| { self.value(value); true });
            match statement {
                Statement::If(node) => { self.block(&mut node.then_block.lock(), function); self.block(&mut node.else_block.lock(), function); }
                Statement::While(node) => self.block(&mut node.block.lock(), function),
                Statement::Repeat(node) => self.block(&mut node.block.lock(), function),
                Statement::NumericFor(node) => self.block(&mut node.block.lock(), function),
                Statement::GenericFor(node) => self.block(&mut node.block.lock(), function),
                _ => {}
            }
        }
        let mut index = 0;
        while index < block.0.len() && self.regions < 64 {
            let Some(object) = table_constructor_local(&block.0[index]) else { index += 1; continue; };
            if self.inventory.captured.contains(&object.stable_id()) { index += 1; continue; }
            let original = block.0[index].as_assign().unwrap().right[0].as_table().unwrap();
            let crate::TableShape::NewTable { hash, array } = original.2 else { index += 1; continue; };
            let positional = original.0.iter().filter(|(key, _)| key.is_none()).count();
            let mut keyed = original.0.len() - positional;
            if original.0.len() > 32 || keyed > hash as usize
                || original.0.last().is_some_and(|(key, value)| key.is_none() && expands(value))
                || original.0.iter().any(|(key, value)| key.as_ref().is_some_and(|key| !self.can_snapshot_key(key, value, function)))
            {
                index += 1; continue;
            }
            let mut can_raise = false;
            let mut interleave_checks = false;
            for (key, value) in &original.0 {
                // Once a store can fail, no later expression may run early.
                interleave_checks |= can_raise && (key.as_ref().is_some_and(|key| !crate::is_total_pure(key))
                    || !crate::is_total_pure(value));
                can_raise |= key.as_ref().is_some_and(|key| !crate::is_total_table_key(key));
            }
            let initial_fields = original.0.len();
            let mut table = original.clone();
            let mut stores = Vec::new();
            let mut endpoint = None;
            let mut proof = ConstructorMotion { object: object.stable_id(), dependencies: Default::default(), remaining: 4096 };
            for next in index + 1..block.0.len().min(index + 65) {
                if let Statement::SetList(list) = &block.0[next] {
                    if list.tail.is_some() && can_append_set_list(&table, list, &object) { endpoint = Some(next); }
                    break;
                }
                if let Some((key, value)) = block.0[next].as_assign()
                    .and_then(|assign| field_assignment_parts(assign, &object))
                {
                    // These keys remain explicit beside the tail, so each consumes hash syntax.
                    if table.0.len() >= 32 || keyed >= hash as usize
                        || !self.can_snapshot_key(key, value, function)
                        || !crate::table_takes_another_key(&table, key)
                        || !proof.value(key, 0) || !proof.value(value, 0) { break; }
                    can_raise |= !crate::is_total_table_key(key);
                    stores.push((next, table.0.len()));
                    // Repeat the store, not its final value: nil can change collision history.
                    table.0.push((Some(key.clone()), value.clone()));
                    keyed += 1;
                } else if !proof.statement(&block.0[next], 0) { break; }
            }
            let Some(end) = endpoint else { index += 1; continue; };
            let list = block.0[end].as_set_list().unwrap();
            let tail = list.tail.as_ref().unwrap();
            // Retaining positional fields must reproduce the original static array allocation, not an earlier resize.
            if positional > 0 && (!expands(tail) || array as usize != positional + list.values.len()
                + usize::from(!matches!(tail, RValue::VarArg(_))))
            { index += 1; continue; }
            table.0.extend(list.values.iter().cloned().map(|value| (None, single_value(value))));
            table.0.push((None, list.tail.clone().unwrap()));
            if table.hash_padding().is_err() { index += 1; continue; }
            // A private key checker needs no array padding that might overwrite a checked numeric key.
            interleave_checks |= positional > 0 && can_raise;
            let mut prefix = if interleave_checks {
                let mut check = block.0[index].as_assign().unwrap().clone();
                // This private table only checks keys; the final constructor retains allocation and layout.
                check.right[0] = Table::default().into();
                let mut prefix = vec![check.into()];
                for field in &mut table.0[..initial_fields] {
                    prefix.extend(self.snapshots(std::slice::from_mut(field), function));
                    if let Some(key) = &field.0 {
                        prefix.push(Assign::new(vec![Index::new(object.clone().into(), key.clone()).into()],
                            vec![field.1.clone()]).into());
                    }
                }
                prefix
            } else {
                self.snapshots(&mut table.0[..initial_fields], function)
            };
            let mut replacements = Vec::new();
            for (position, field) in stores {
                let mut prefix = self.snapshots(&mut table.0[field..field + 1], function);
                if can_raise {
                    let mut store = block.0[position].as_assign().unwrap().clone();
                    store.left[0].as_index_mut().unwrap().right = Box::new(table.0[field].0.clone().unwrap());
                    store.right[0] = table.0[field].1.clone();
                    prefix.push(store.into());
                }
                replacements.push((position, prefix));
            }
            let mut initializer = block.0[index].as_assign().unwrap().clone();
            initializer.right[0].as_table_mut().unwrap().0.clone_from_slice(&table.0[..initial_fields]);
            let mut final_store = initializer.clone();
            final_store.prefix = !can_raise;
            final_store.node_origin.merge(&list.node_origin);
            final_store.right[0] = table.into();
            block.0[end] = final_store.into();
            if can_raise && !interleave_checks { prefix.push(initializer.into()); }
            let inserted = prefix.len();
            for (position, replacement) in replacements.into_iter().rev() {
                block.0.splice(position..=position, replacement);
            }
            block.0.splice(index..=index, prefix);
            self.regions += 1;
            index += inserted;
        }
    }
}

fn lower_array_keys(table: &mut Table) -> Result<usize, &'static str> {
    let crate::TableShape::NewTable { hash, array } = table.2 else { return Ok(0); };
    let positional = table.0.iter().filter(|(key, _)| key.is_none()).count();
    // Positional fields have their own numbering: converting `[2]` in
    // `{1, [2] = nil, 3}` would shift the final store from index 2 to 3.
    if positional > 0 { return Ok(positional); }
    let sequential = table.0.iter().filter_map(|(key, _)| key.as_ref().and_then(|key| table.array_index(key)))
        .enumerate().all(|(slot, index)| index == slot + 1);
    if !sequential {
        // Pad the array before these stores, retaining their explicit keys and
        // order. Their keyed syntax must still fit the original hash allocation.
        return if table.0.len() <= hash as usize { Ok(0) }
            else { Err("nonsequential constructor stores into a preallocated array") };
    }
    let mut slots = 0;
    for (key, value) in &mut table.0 {
        if let Some(RValue::Literal(crate::Literal::Number(index))) = key
            && *index >= 1.0 && *index <= f64::from(array) && index.fract() == 0.0
        {
            if *index != (slots + 1) as f64 {
                return Err("nonsequential constructor stores into a preallocated array");
            }
            *key = None;
            *value = single_value(std::mem::replace(value, crate::Literal::Nil.into()));
        }
        slots += usize::from(key.is_none());
    }
    Ok(slots)
}

/// Whether Luau gives the printed `local object = {}` the array part the
/// bytecode allocated without any `nil` items: it sizes an empty constructor
/// declared alone from the stores to the local that follow (`TableShape.cpp`).
fn sized_by_stores(table: &Table, rest: &[Statement], object: &RcLocal) -> bool {
    let crate::TableShape::NewTable { array, .. } = table.2 else { return false };
    array > 0
        && table.0.is_empty()
        && !rest.iter().any(|statement| matches!(statement, Statement::SetList(list) if &list.object_local == object))
        && {
            let mut prediction = ArrayPrediction { object, size: 0, loops: Default::default(), fields: Default::default() };
            prediction.block(rest);
            prediction.size == array
        }
}

/// Luau's `predictTableShapes` for one table, over the printed statements in
/// source order, nested blocks and closures included: `object[n] = v` grows
/// the array part when `n` is the next index; `object[i] = v` in a
/// `for i = 1, k` loop (`k <= 16`, no step) sizes a still-empty one to `k`;
/// each distinct `object.name = v` adds a hash node (`fields`). Compound
/// assignments and declarations never count.
struct ArrayPrediction<'a> {
    object: &'a RcLocal,
    size: u32,
    loops: rustc_hash::FxHashMap<RcLocal, u32>,
    fields: rustc_hash::FxHashSet<Vec<u8>>,
}

impl ArrayPrediction<'_> {
    fn block(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign(assign) if !assign.prefix && !crate::formatter::prints_as_compound(assign) => {
                for left in &assign.left {
                    if let LValue::Index(Index { left, right: key, .. }) = left
                        && let RValue::Local(base) = &**left
                        && base == self.object
                    {
                        match &**key {
                            RValue::Literal(crate::Literal::Number(index)) if *index == f64::from(self.size) + 1.0 => {
                                self.size += 1;
                            }
                            RValue::Local(counter) if self.size == 0 => {
                                if let Some(&bound) = self.loops.get(counter) {
                                    self.size = bound;
                                }
                            }
                            RValue::Literal(crate::Literal::String(name)) if crate::formatter::Formatter::<String>::is_valid_name(name) => {
                                self.fields.insert(name.clone());
                            }
                            _ => {}
                        }
                    }
                }
                for right in &assign.right {
                    self.closures(right);
                }
                return;
            }
            Statement::NumericFor(node) => {
                for value in [&node.initial, &node.limit, &node.step] {
                    self.closures(value);
                }
                if let (
                    RValue::Literal(crate::Literal::Number(initial)),
                    RValue::Literal(crate::Literal::Number(limit)),
                    RValue::Literal(crate::Literal::Number(step)),
                ) = (&node.initial, &node.limit, &node.step)
                    && *initial == 1.0
                    && *step == 1.0
                    && (1.0..=16.0).contains(limit)
                {
                    self.loops.insert(node.counter.clone(), *limit as u32);
                }
                self.block(&node.block.lock());
                return;
            }
            _ => {}
        }
        statement.traverse_rvalues_ref(&mut |value| {
            if let RValue::Closure(closure) = value {
                self.block(&closure.function.lock().body);
            }
        });
        match statement {
            Statement::If(node) => {
                self.block(&node.then_block.lock());
                self.block(&node.else_block.lock());
            }
            Statement::While(node) => self.block(&node.block.lock()),
            Statement::Repeat(node) => self.block(&node.block.lock()),
            Statement::GenericFor(node) => self.block(&node.block.lock()),
            _ => {}
        }
    }

    fn closures(&mut self, value: &RValue) {
        let mut visit = |value: &RValue| {
            if let RValue::Closure(closure) = value {
                self.block(&closure.function.lock().body);
            }
        };
        visit(value);
        value.traverse_rvalues_ref(&mut visit);
    }
}

fn reserve_allocation_slots(table: &mut Table) -> Result<(), &'static str> {
    let crate::TableShape::NewTable { array, .. } = table.2 else { return Ok(()); };
    let slots = lower_array_keys(table)?;
    let missing = (array as usize).saturating_sub(slots);
    if missing > 0 {
        if missing > crate::table::MAX_ALLOCATION_PADDING || table.0.last().is_some_and(|(key, value)| key.is_none() && expands(value)) {
            return Err(LARGE_ALLOCATION);
        }
        pad_array_slots(table, slots, array as usize)?;
    }
    table.hash_padding().map(|_| ())
}

fn reserve_list_slots(table: &mut Table, statements: &[Statement], object: &RcLocal) -> Result<bool, &'static str> {
    let mut slots = 0;
    // The slots the stores write whatever a trailing call returns.
    let mut written = 0;
    // The slots the stores fill between them: compiler output continues each
    // batch where the last one (or the folded items) ended.
    let mut stored = 0usize;
    for statement in statements {
        if let Statement::SetList(list) = statement
            && &list.object_local == object
        {
            // A trailing `...` takes no slot of its own; a call takes one.
            let tail = list.tail.as_ref().is_some_and(|tail| !matches!(tail, RValue::VarArg(_)));
            let end = list.index.saturating_sub(1).saturating_add(list.values.len());
            slots = slots.max(end.saturating_add(usize::from(tail)));
            written = written.max(end);
            stored = stored.saturating_add(list.values.len() + usize::from(tail));
        }
        // Assigned again, the local names another table.
        if writes_local(statement, object) {
            break;
        }
    }
    // A `nil` item stores after every keyed entry: it must not clear one the
    // stores may leave alone (`{[2] = x, f()}` keeps `x` when `f()` returns
    // nothing).
    for (key, _) in &table.0 {
        match key {
            None => {}
            Some(RValue::Literal(crate::Literal::Number(index))) => {
                if index.fract() == 0.0 && *index > written as f64 && *index <= slots as f64 {
                    slots = *index as usize - 1;
                }
            }
            Some(RValue::Literal(_)) => {}
            Some(_) => slots = slots.min(written),
        }
    }
    let listed = table.0.iter().filter(|(key, _)| key.is_none()).count();
    if slots <= listed || table.0.last().is_some_and(|(key, value)| key.is_none() && expands(value)) {
        return Ok(false);
    }
    // Compiler output fills every slot past the folded items with a store,
    // so the pad below stays bounded by the stores the output prints anyway.
    if slots - listed > stored.saturating_add(MAX_LIST_GAP) {
        return Err(LIST_INDEX_GAP);
    }
    pad_array_slots(table, listed, slots)?;
    Ok(true)
}

fn pad_array_slots(table: &mut Table, listed: usize, slots: usize) -> Result<(), &'static str> {
    // With no positional fields, reserve before keyed stores: a computed key
    // may address the array. Luau flushes these nil items before the first key.
    let position = if listed == 0 { 0 } else { table.0.len() };
    // An explicit key could already hold a value in a slot that padding clears.
    if table.0[..position].iter().any(|(key, value)| {
        let aliases = match key {
            Some(RValue::Literal(crate::Literal::Number(index))) => {
                index.fract() == 0.0 && *index > listed as f64 && *index <= slots as f64
            }
            None | Some(RValue::Literal(_)) => false,
            Some(_) => true,
        };
        aliases && !matches!(value, RValue::Literal(crate::Literal::Nil))
    }) {
        return Err("array allocation padding that could overwrite an explicit key");
    }
    table.0.splice(position..position, std::iter::repeat_n((None, crate::Literal::Nil.into()), slots - listed));
    Ok(())
}

/// Whether `statement`, its nested blocks included, assigns `local`.
fn writes_local(statement: &Statement, local: &RcLocal) -> bool {
    statement.values_written().contains(&local)
        || match statement {
            Statement::If(node) => {
                node.then_block.lock().0.iter().any(|statement| writes_local(statement, local))
                    || node.else_block.lock().0.iter().any(|statement| writes_local(statement, local))
            }
            Statement::While(node) => node.block.lock().0.iter().any(|statement| writes_local(statement, local)),
            Statement::Repeat(node) => node.block.lock().0.iter().any(|statement| writes_local(statement, local)),
            Statement::NumericFor(node) => node.block.lock().0.iter().any(|statement| writes_local(statement, local)),
            Statement::GenericFor(node) => node.block.lock().0.iter().any(|statement| writes_local(statement, local)),
            _ => false,
        }
}

/// Whether the run of stores to `object` that `statements` starts with ends
/// at a SETLIST of it.
fn set_list_follows(statements: &[Statement], object: &RcLocal) -> bool {
    for statement in statements {
        match statement {
            Statement::SetList(list) => return &list.object_local == object,
            statement if statement.as_assign().and_then(|assign| field_assignment_parts(assign, object)).is_some() => {}
            _ => return false,
        }
    }
    false
}

fn lone_callback_field(statements: &[Statement], object: &RcLocal) -> bool {
    let Some(first) = statements.first() else { return false; };
    if first.as_assign().and_then(|assign| field_assignment_parts(assign, object)).is_none() { return false; }
    let mut callback = false;
    crate::inline_temps::collect_closures_in_statement(first, &mut |_| callback = true);
    if !callback { return false; }
    !statements.get(1).is_some_and(|next| {
        next.as_assign().and_then(|assign| field_assignment_parts(assign, object))
            .is_some_and(|(key, value)| can_fold_table_field_assignment(key, value, object))
            || matches!(next, Statement::SetList(list) if can_append_set_list(&Table::default(), list, object))
    })
}

fn observed_before(statements: &[Statement], local: &RcLocal, remaining: &mut usize, depth: usize) -> bool {
    if depth >= 64 { return true; }
    for statement in statements {
        if *remaining == 0 { return true; }
        *remaining -= 1;
        if statement.any_local_read(&mut |read| read == local)
            || statement.values_written().into_iter().any(|written| written == local) {
            return true;
        }
        let nested = match statement {
            Statement::If(branch) => observed_before(&branch.then_block.lock().0, local, remaining, depth + 1)
                || observed_before(&branch.else_block.lock().0, local, remaining, depth + 1),
            Statement::While(loop_) => observed_before(&loop_.block.lock().0, local, remaining, depth + 1),
            Statement::Repeat(loop_) => observed_before(&loop_.block.lock().0, local, remaining, depth + 1),
            Statement::NumericFor(loop_) => observed_before(&loop_.block.lock().0, local, remaining, depth + 1),
            Statement::GenericFor(loop_) => observed_before(&loop_.block.lock().0, local, remaining, depth + 1),
            _ => false,
        };
        if nested { return true; }
    }
    false
}

fn expands(value: &RValue) -> bool {
    matches!(
        value,
        RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)
    )
}

fn single_value(value: RValue) -> RValue {
    match value {
        RValue::Call(call) => crate::Select::Call(call).into(),
        RValue::MethodCall(call) => crate::Select::MethodCall(call).into(),
        RValue::VarArg(vararg) => crate::Select::VarArg(vararg).into(),
        value => value,
    }
}

fn can_append_set_list(table: &Table, list: &crate::SetList, object: &RcLocal) -> bool {
    can_append_set_list_at(table, table.0.iter().filter(|(key, _)| key.is_none()).count(), list, object)
}

fn can_append_set_list_at(table: &Table, array_len: usize, list: &crate::SetList, object: &RcLocal) -> bool {
    list.object_local == *object
        && list.index == 1 + array_len
        && !table.0.last().is_some_and(|(key, value)| key.is_none() && expands(value))
        // Luau flushes array entries before every keyed field. Appending at
        // the exact next list index therefore retains numeric-key overwrites,
        // nil stores and dynamic-key errors in their original order.
        && !list.values.iter().chain(list.tail.iter())
            .any(|value| value.any_local_read(&mut |read| read == object))
}

/// Sink an unobservable, total table allocation across intervening local
/// declarations so its first field writes become contiguous. This recovers
/// shapes such as PortalAnimator's `Model/Center/Parts` return without moving
/// the intervening call into the constructor.
fn sink_total_table_declarations(
    block: &mut Block,
    captured: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let mut changed = false;
    let mut index = 0;
    // A successful move only permutes local declarations within their run, so
    // its terminating non-declaration stays at the same index. Find each run's
    // endpoint once before examining expensive dependency/read predicates.
    let mut declarations_end = 0;
    while index + 2 < block.0.len() {
        let Some(object) = table_constructor_local(&block.0[index]) else {
            index += 1;
            continue;
        };
        if captured.contains(&object) {
            index += 1;
            continue;
        }
        if declarations_end <= index {
            declarations_end = index + 1;
            while declarations_end < block.0.len()
                && is_intervening_local_declaration(&block.0[declarations_end])
            {
                declarations_end += 1;
            }
        }
        if declarations_end == index + 1
            || declarations_end >= block.0.len()
            || block.0[declarations_end].as_assign()
                .and_then(|assign| field_assignment_parts(assign, &object)).is_none()
        {
            index += 1;
            continue;
        }
        let table = block.0[index].as_assign().unwrap().right[0]
            .as_table()
            .unwrap();
        if !crate::side_effects::is_total_table(table) {
            index += 1;
            continue;
        }
        let dependencies = table
            .values_read()
            .into_iter()
            .cloned()
            .collect::<rustc_hash::FxHashSet<_>>();
        if dependencies.iter().any(|local| captured.contains(local)) {
            index += 1;
            continue;
        }

        let mut field_index = index + 1;
        while field_index < block.0.len()
            && is_intervening_local_declaration(&block.0[field_index])
            && !block.0[field_index].any_local_read(&mut |read| read == &object)
            && !crate::inline_temps::statement_writes_any_local(
                &block.0[field_index],
                &dependencies,
            )
        {
            field_index += 1;
        }
        if field_index == index + 1
            || field_index >= block.0.len()
            || !block.0[field_index]
                .as_assign()
                .and_then(|assign| field_assignment_parts(assign, &object))
                .is_some_and(|(key, value)| absorbs_store(table, key, value))
        {
            index += 1;
            continue;
        }

        block.0[index..field_index].rotate_left(1);
        changed = true;
        index = field_index;
    }
    changed
}

#[cfg(test)]
fn sink_total_table_declarations_reference(
    block: &mut Block,
    captured: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let mut changed = false;
    let mut index = 0;
    while index + 2 < block.0.len() {
        let Some(object) = table_constructor_local(&block.0[index]) else {
            index += 1;
            continue;
        };
        if captured.contains(&object) {
            index += 1;
            continue;
        }
        let table = block.0[index].as_assign().unwrap().right[0]
            .as_table()
            .unwrap();
        if !crate::side_effects::is_total_table(table) {
            index += 1;
            continue;
        }
        let dependencies = table
            .values_read()
            .into_iter()
            .cloned()
            .collect::<rustc_hash::FxHashSet<_>>();
        if dependencies.iter().any(|local| captured.contains(local)) {
            index += 1;
            continue;
        }

        let mut field_index = index + 1;
        while field_index < block.0.len()
            && is_intervening_local_declaration(&block.0[field_index])
            && !block.0[field_index]
                .values_read()
                .iter()
                .any(|read| *read == &object)
            && !crate::inline_temps::statement_writes_any_local(
                &block.0[field_index],
                &dependencies,
            )
        {
            field_index += 1;
        }
        if field_index == index + 1
            || field_index >= block.0.len()
            || block.0[field_index]
                .as_assign()
                .and_then(|assign| field_assignment_parts(assign, &object))
                .is_none()
        {
            index += 1;
            continue;
        }

        let declaration = block.0.remove(index);
        block.0.insert(field_index - 1, declaration);
        changed = true;
        index = field_index;
    }
    changed
}


fn is_intervening_local_declaration(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Assign(assign)
            if assign.prefix
                && !assign.parallel
                && assign.left.iter().all(|left| matches!(left, LValue::Local(_)))
    ) || matches!(statement, Statement::Comment(_) | Statement::Empty(_))
}

/// Delay only an unobserved allocation and stable local/literal reads. Calls,
/// branch selection and stores to other objects stay at their original sites.
/// The target's first use must be a field/list write that the existing ordered
/// constructor builder can consume. This is independent of any UI API name.
fn sink_private_constructor_regions(
    block: &mut Block,
    captured: &rustc_hash::FxHashSet<RcLocal>,
) -> bool {
    let mut changed = false;
    let mut index = 0;
    while index + 2 < block.0.len() {
        let Some(object) = table_constructor_local(&block.0[index]) else { index += 1; continue; };
        if object.has_source_binding() || captured.contains(&object)
            || matches!(&block.0[index + 1], Statement::Comment(comment) if comment.trailing) {
            index += 1;
            continue;
        }
        let mut proof = ConstructorMotion { object: object.stable_id(), dependencies: Default::default(), remaining: 4096 };
        let initializer = &block.0[index].as_assign().unwrap().right[0];
        if !proof.initializer(initializer, captured, 0) { index += 1; continue; }
        let table = initializer.as_table().unwrap();
        let mut destination = None;
        // Bound every proposal independently; failed proof leaves the region
        // untouched. No wall-clock or worker-dependent acceptance budget.
        for next in index + 1..block.0.len().min(index + 65) {
            let statement = &block.0[next];
            let endpoint = match statement {
                Statement::Assign(assign) => field_assignment_parts(assign, &object)
                    // Preserve statement function definitions and callback
                    // property layout; motion must improve the output tree.
                    .is_some_and(|(key, value)| !matches!(value, RValue::Closure(_))
                        && can_fold_table_field_assignment(key, value, &object)
                        && absorbs_store(table, key, value)),
                Statement::SetList(list) => can_append_set_list(table, list, &object),
                _ => false,
            };
            if endpoint {
                if next > index + 1 { destination = Some(next); }
                break;
            }
            if !proof.statement(statement, 0) { break; }
        }
        if let Some(next) = destination {
            block.0[index..next].rotate_left(1);
            crate::telemetry::count("constructor_regions_sunk", 1);
            changed = true;
            index = next;
        } else {
            index += 1;
        }
    }
    changed
}

struct ConstructorMotion {
    object: u64,
    dependencies: rustc_hash::FxHashSet<u64>,
    remaining: usize,
}

impl ConstructorMotion {
    fn tick(&mut self, depth: usize, width: usize) -> bool {
        if depth > 32 || self.remaining == 0 || width >= self.remaining { return false; }
        self.remaining -= 1;
        true
    }

    fn initializer(&mut self, value: &RValue, captured: &rustc_hash::FxHashSet<RcLocal>, depth: usize) -> bool {
        if !self.tick(depth, 0) { return false; }
        match value {
            RValue::Literal(_) => true,
            RValue::Local(local) => {
                if local.stable_id() == self.object || captured.contains(local) { return false; }
                self.dependencies.insert(local.stable_id());
                true
            }
            RValue::Table(table) => table.0.len().saturating_mul(2) < self.remaining
                && table.0.iter().all(|(key, value)| key.as_ref().is_none_or(|key|
                    self.tick(depth + 1, 0) && crate::is_total_table_key(key))
                    && self.initializer(value, captured, depth + 1)),
            // Keep callback layout, snapshots, dynamic-key errors and open
            // result tails. Type/API naming evidence is never a motion proof.
            _ => false,
        }
    }

    fn value(&mut self, value: &RValue, depth: usize) -> bool {
        let width = match value {
            RValue::Table(table) => table.0.len().saturating_mul(2),
            RValue::Call(call) | RValue::Select(crate::Select::Call(call)) => call.arguments.len() + 1,
            RValue::MethodCall(call) | RValue::Select(crate::Select::MethodCall(call)) => call.arguments.len() + 1,
            RValue::Closure(closure) => closure.upvalues.len(),
            _ => 3,
        };
        if !self.tick(depth, width) { return false; }
        match value {
            RValue::Local(local) if local.stable_id() == self.object => return false,
            RValue::Closure(closure) => {
                self.remaining -= closure.upvalues.len();
                return closure.upvalues.iter().all(|upvalue| {
                    let (crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local)) = upvalue;
                    local.stable_id() != self.object
                });
            }
            _ => {}
        }
        value.visit_rvalues(&mut |child| self.value(child, depth + 1))
    }

    fn statement(&mut self, statement: &Statement, depth: usize) -> bool {
        if !self.tick(depth, 0) { return false; }
        match statement {
            Statement::Assign(assign) => {
                if assign.parallel || assign.left.len().saturating_add(assign.right.len()) >= self.remaining {
                    return false;
                }
                for left in &assign.left {
                    if !self.tick(depth + 1, 0) { return false; }
                    match left {
                        LValue::Local(local) if local.stable_id() == self.object
                            || self.dependencies.contains(&local.stable_id()) => return false,
                        LValue::Index(index) if !self.value(&index.left, depth + 1)
                            || !self.value(&index.right, depth + 1) => return false,
                        _ => {}
                    }
                }
                assign.right.iter().all(|value| self.value(value, depth + 1))
            }
            Statement::If(branch) => self.value(&branch.condition, depth + 1)
                && self.block(&branch.then_block.lock(), depth + 1)
                && self.block(&branch.else_block.lock(), depth + 1),
            Statement::Call(call) => call.arguments.len() < self.remaining
                && self.value(&call.value, depth + 1)
                && call.arguments.iter().all(|value| self.value(value, depth + 1)),
            Statement::MethodCall(call) => call.arguments.len() < self.remaining
                && self.value(&call.value, depth + 1)
                && call.arguments.iter().all(|value| self.value(value, depth + 1)),
            Statement::Empty(_) | Statement::Comment(_) => true,
            // No control transfer, loop, close boundary or opaque SETLIST is
            // crossed. Both if arms must satisfy the same dependency proof.
            _ => false,
        }
    }

    fn block(&mut self, block: &Block, depth: usize) -> bool {
        block.0.len() < self.remaining && block.0.iter().all(|statement| self.statement(statement, depth))
    }
}

/// Recover a constructor field that an inlined helper immediately drains:
///
/// `local p = { ..., children = C }; local c = p.children; p.children = nil`
/// becomes `local p = { ... }; local c = C`.
///
/// The field must be the last constructor entry and no earlier entry may name
/// the same slot (`{99, [1] = 42}` keeps `99` in slot 1 once `[1] = 42` goes),
/// so evaluation order and the final raw-table contents are identical. The
/// regular table/tree inliner can then consume `p` and `c` from the leaves
/// upward.
fn extract_drained_constructor_fields(block: &mut Block) -> bool {
    let mut changed = false;
    let mut index = 0;
    while index + 2 < block.0.len() {
        let Some((object, key)) =
            drained_field_pattern(&block.0[index], &block.0[index + 1], &block.0[index + 2])
        else {
            index += 1;
            continue;
        };

        let table = block.0[index].as_assign_mut().unwrap().right[0]
            .as_table_mut()
            .unwrap();
        let Some((Some(last_key), _)) = table.0.last() else {
            index += 1;
            continue;
        };
        if last_key != &key
            || table
                .0
                .iter()
                .take(table.0.len() - 1)
                .any(|(existing, _)| may_name_slot(existing.as_ref(), &key))
        {
            index += 1;
            continue;
        }
        let (_, value) = table.0.pop().unwrap();
        if value.any_local_read(&mut |read| read == &object) {
            table.0.push((Some(key), value));
            index += 1;
            continue;
        }

        block.0[index + 1].as_assign_mut().unwrap().right[0] = value;
        block.0.remove(index + 2);
        changed = true;
        index += 1;
    }
    changed
}

fn drained_field_pattern(
    constructor: &Statement,
    alias: &Statement,
    clear: &Statement,
) -> Option<(RcLocal, RValue)> {
    let object = table_constructor_local(constructor)?;

    let Statement::Assign(alias) = alias else {
        return None;
    };
    if !alias.prefix || alias.parallel || alias.left.len() != 1 || alias.right.len() != 1 {
        return None;
    }
    let LValue::Local(alias_local) = &alias.left[0] else {
        return None;
    };
    if alias_local == &object {
        return None;
    }
    let RValue::Index(alias_index) = &alias.right[0] else {
        return None;
    };
    if !matches!(alias_index.left.as_ref(), RValue::Local(local) if local == &object)
        || !stable_drained_key(&alias_index.right)
    {
        return None;
    }
    let key = (*alias_index.right).clone();

    let Statement::Assign(clear) = clear else {
        return None;
    };
    if clear.prefix
        || clear.parallel
        || clear.left.len() != 1
        || !matches!(
            clear.right.as_slice(),
            [RValue::Literal(crate::Literal::Nil)]
        )
    {
        return None;
    }
    let LValue::Index(clear_index) = &clear.left[0] else {
        return None;
    };
    if !matches!(clear_index.left.as_ref(), RValue::Local(local) if local == &object)
        || clear_index.right.as_ref() != &key
    {
        return None;
    }
    Some((object, key))
}

fn stable_drained_key(key: &RValue) -> bool {
    crate::side_effects::is_total_table_key(key)
}

/// Whether a constructor entry keyed `existing` (`None`: positional) may
/// store into the slot of the literal `key`. Positional entries fill 1, 2, ...
/// (a call or `...` last, any number of them), a computed key any slot;
/// numbers name slots by value (`[0]` and `[-0]` are one slot).
fn may_name_slot(existing: Option<&RValue>, key: &RValue) -> bool {
    use crate::Literal;
    let RValue::Literal(literal) = key else { return true };
    match existing {
        None => matches!(literal, Literal::Number(_)),
        Some(existing @ RValue::Literal(_)) => crate::same_table_key(existing, key),
        Some(_) => true,
    }
}

fn table_constructor_local(statement: &Statement) -> Option<RcLocal> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Local(local) = &assign.left[0] else {
        return None;
    };
    let RValue::Table(table) = &assign.right[0] else {
        return None;
    };
    if table.any_local_read(&mut |read| read == local) {
        return None;
    }
    Some(local.clone())
}

fn field_assignment_parts<'a>(
    assign: &'a Assign,
    object_local: &RcLocal,
) -> Option<(&'a RValue, &'a RValue)> {
    if assign.prefix || assign.parallel || assign.left.len() != 1 || assign.right.len() != 1 {
        return None;
    }
    let LValue::Index(Index { left, right, .. }) = &assign.left[0] else {
        return None;
    };
    let RValue::Local(local) = left.as_ref() else {
        return None;
    };
    if local != object_local {
        return None;
    }
    Some((right.as_ref(), &assign.right[0]))
}

fn can_fold_table_field_assignment(key: &RValue, value: &RValue, object_local: &RcLocal) -> bool {
    !key.any_local_read(&mut |read| read == object_local)
        && !value.any_local_read(&mut |read| read == object_local)
}

// A contiguous field keeps key evaluation, then value evaluation, then the
// store at the same position. Keys may call or raise; no other evaluation is
// crossed and the fresh table cannot be observed by a captured reference.

fn field_assignment_key_value(assign: Assign) -> (RValue, RValue) {
    let key = *assign
        .left
        .into_iter()
        .next()
        .unwrap()
        .into_index()
        .unwrap()
        .right;
    let value = assign.right.into_iter().next().unwrap();
    (key, value)
}

/// Where a contiguous field store lands in the constructor being rebuilt.
#[derive(Clone, Copy)]
enum Placement {
    /// Take the key's slot. Replacing an entry in place moves the new value
    /// ahead of every entry after it, so this requires the slot and every
    /// crossed entry to evaluate nothing (template placeholders or constants).
    Replace(usize),
    /// A store after a fresh `nil` slot: drop the slot and append, keeping the
    /// value after every intervening evaluation.
    MoveToEnd(usize),
    Append,
}

/// The placement for a store to `key`, or `None` when the constructor already
/// lists `key` and cannot absorb the store. The store then stays a statement:
/// `{ value = a, value = b }` is never how a table is written, and the
/// statement form evaluates in exactly the same order.
/// `appended_slot_keys`: the run appended a key whose slot the constructor
/// already lists; a store to such a slot lands after that entry.
fn placement(
    table: &Table,
    initial_len: usize,
    key: &RValue,
    listed: &crate::ListedKeys,
    appended_slot_keys: bool,
) -> Option<Placement> {
    let window = initial_len.min(table.0.len());
    match last_entry_for(&table.0[..window], key) {
        Some(_) if appended_slot_keys && last_entry_for(&table.0[window..], key).is_some() => None,
        Some(position) if !keeps_listed_key(table, position, key) => None,
        // The value takes the listed key's place, ahead of every entry after
        // it, appended stores included (`{a = 1, b = 2}; t.c = g(); t.a = h()`
        // must not become `{a = h(), b = 2, c = g()}`).
        Some(position) if inert_suffix(table, position, table.0.len()) => {
            Some(Placement::Replace(position))
        }
        Some(position)
            if matches!(&table.0[position].1, RValue::Literal(crate::Literal::Nil))
                && crate::is_total_table_key(key) =>
        {
            Some(Placement::MoveToEnd(position))
        }
        _ if listed.lists(table, key) => None,
        _ => Some(Placement::Append),
    }
}

/// Whether folding a store into a DUPTABLE constructor keeps the order
/// `pairs` visits its keys in. The template's hash part has nodes for its
/// keys rounded up to a power of two; a store adding a key past that
/// rehashes the table, and a constructor printing the key would be a larger
/// template, laid out otherwise: `{a = 1, b = 2}; t.c = 3` is not `{a = 1,
/// b = 2, c = 3}` under `pairs` (fr-t1110 F2). A template's keys all exist
/// before its stores, so moving one to the end (a `nil` slot) changes the
/// order of insertion too.
fn keeps_template_layout(table: &Table, placement: Placement, key: &RValue, value: &RValue) -> bool {
    match placement {
        Placement::Replace(position) => crate::table_replaces_entry(table, position, value),
        Placement::MoveToEnd(position) => crate::table_moves_entry_to_end(table, position),
        Placement::Append => crate::table_takes_another_key(table, key),
    }
}

/// Whether the constructor could take a store to `key` right now. Sinking a
/// declaration toward a store it cannot absorb only moves the table.
fn absorbs_store(table: &Table, key: &RValue, value: &RValue) -> bool {
    match last_entry_for(&table.0, key) {
        None => crate::table_takes_another_key(table, key),
        Some(position) => keeps_listed_key(table, position, key)
            && ((inert_suffix(table, position, table.0.len())
                    && crate::table_replaces_entry(table, position, value))
                || (matches!(&table.0[position].1, RValue::Literal(crate::Literal::Nil))
                    && crate::is_total_table_key(key)
                    && crate::table_moves_entry_to_end(table, position))),
    }
}

/// Whether the entry at `position` keeps its key under a store to `key`
/// ([`crate::keeps_listed_key`]: a `nil` slot does not keep `[0]` under
/// `[-0]`).
fn keeps_listed_key(table: &Table, position: usize, key: &RValue) -> bool {
    let (listed, value) = &table.0[position];
    crate::keeps_listed_key(listed.as_ref(), value, key)
}

fn insert_table_entry(
    table: &mut Table,
    placement: Placement,
    key: RValue,
    value: RValue,
    listed: &mut crate::ListedKeys,
) {
    match placement {
        Placement::Replace(position) => table.0[position].1 = value,
        // The slot keeps its key ([`keeps_listed_key`]).
        Placement::MoveToEnd(position) => {
            let (listed_key, _) = table.0.remove(position);
            table.0.push((listed_key, value));
        }
        Placement::Append => {
            listed.add(&key);
            table.0.push((Some(key), value));
        }
    }
}

/// DUPTABLE templates are keyed placeholders. Keep their logical order
/// while replacing/removing entries, without repeatedly scanning or shifting
/// the prefix. [`placement`] searches exactly the first `initial_len` *live*
/// entries, including appended entries that enter that window after a
/// removal; `boundary` tracks that same moving window in stable slot indices.
/// Uncommon dynamic keys and SETLIST flush back to the general implementation.
#[cfg_attr(test, derive(Clone))]
struct PlaceholderEntries {
    /// Every live slot of each key, in slot order.
    positions: rustc_hash::FxHashMap<Vec<u8>, Vec<usize>>,
    non_inert: std::collections::BTreeSet<usize>,
    removed: Vec<bool>,
    boundary: usize,
}

impl PlaceholderEntries {
    fn new(table: &Table) -> Option<Self> {
        if table.0.len() < 16 || !table.0.iter().all(|(key, value)| {
            matches!(key, Some(RValue::Literal(crate::Literal::String(_))))
                && crate::is_inert_entry_value(value)
        }) { return None; }
        let mut positions: rustc_hash::FxHashMap<_, Vec<_>> = Default::default();
        for (index, (key, _)) in table.0.iter().enumerate() {
            let Some(RValue::Literal(crate::Literal::String(key))) = key else { unreachable!() };
            positions.entry(key.clone()).or_default().push(index);
        }
        Some(Self { positions, non_inert: Default::default(),
            removed: vec![false; table.0.len()], boundary: table.0.len() - 1 })
    }

    /// [`placement`] over stable slot indices.
    fn placement(&self, table: &Table, key: &RValue) -> Option<Placement> {
        let RValue::Literal(crate::Literal::String(bytes)) = key else { unreachable!() };
        let Some(positions) = self.positions.get(bytes).filter(|positions| !positions.is_empty()) else {
            return Some(Placement::Append);
        };
        let Some(position) = positions.iter().rev().copied().find(|position| *position <= self.boundary) else {
            // Only an appended copy lists the key.
            return None;
        };
        if self.non_inert.range(position..).next().is_none() {
            // Ahead of every later entry, appended stores included.
            Some(Placement::Replace(position))
        } else if matches!(&table.0[position].1, RValue::Literal(crate::Literal::Nil)) {
            Some(Placement::MoveToEnd(position))
        } else {
            None
        }
    }

    fn insert(&mut self, table: &mut Table, placement: Placement, key: RValue, value: RValue) {
        let RValue::Literal(crate::Literal::String(bytes)) = &key else { unreachable!() };
        let inert_value = crate::is_inert_entry_value(&value);
        match placement {
            Placement::Replace(position) => {
                table.0[position].1 = value;
                if !inert_value { self.non_inert.insert(position); }
                return;
            }
            Placement::MoveToEnd(position) => {
                self.removed[position] = true;
                let positions = self.positions.get_mut(bytes).unwrap();
                let slot = positions.iter().rposition(|slot| *slot == position).unwrap();
                positions.remove(slot);
                // Removed slots are always inside the window. The immediately
                // following slot therefore remains live, or is appended below.
                self.boundary += 1;
            }
            Placement::Append => {}
        }
        let index = table.0.len();
        self.positions.entry(bytes.clone()).or_default().push(index);
        self.removed.push(false);
        if !inert_value { self.non_inert.insert(index); }
        table.0.push((Some(key), value));
    }

    fn finish(self, table: &mut Table) {
        let mut removed = self.removed.into_iter();
        table.0.retain(|_| !removed.next().expect("one marker per stable entry"));
    }
}

/// The last of `entries` storing into `key`'s slot: the one a store to it
/// overwrites (`{[0] = 0, [-0] = 10}` keeps 10 in slot 0).
fn last_entry_for(entries: &[(Option<RValue>, RValue)], key: &RValue) -> Option<usize> {
    entries.iter().rposition(|(existing, _)| existing.as_ref().is_some_and(|existing| crate::same_table_key(existing, key)))
}

fn inert_suffix(table: &Table, position: usize, initial_len: usize) -> bool {
    table.0[position..initial_len].iter().all(|(key, value)| {
        key.as_ref()
            .is_some_and(crate::side_effects::is_total_table_key)
            && crate::is_inert_entry_value(value)
    })
}

