/** Première page, complétée jusqu'à `wanted` lignes si la liste avait été dépliée. */
export async function firstRows(query, wanted) {
  const first = await query(0)
  while (first.items.length < Math.min(wanted, first.count)) {
    const next = await query(first.items.length)
    if (!next.items.length) break
    first.items.push(...next.items)
  }
  return first
}
