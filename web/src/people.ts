/** One person as typed: `Budi <budi@client.example>`. The host is made lower case,
 * as the format asks. */
export function parsePerson(line: string): { name: string; email: string } | null {
  const found = /^\s*([^<>]+?)\s*<\s*([^<>\s]+@[^<>\s]+)\s*>\s*$/.exec(line);
  if (!found) return null;
  const at = found[2]!.lastIndexOf("@");
  return { name: found[1]!, email: found[2]!.slice(0, at) + found[2]!.slice(at).toLowerCase() };
}
