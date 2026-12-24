/** One person as typed: `Budi <budi@client.example>`. */
export function parsePerson(line: string): { name: string; email: string } | null {
  const found = /^\s*([^<>]+?)\s*<\s*([^<>\s]+@[^<>\s]+)\s*>\s*$/.exec(line);
  return found ? { name: found[1]!, email: found[2]! } : null;
}
