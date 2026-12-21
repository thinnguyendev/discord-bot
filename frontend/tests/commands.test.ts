import { expect, test } from 'bun:test';
import { commands, normalize } from '../src/services/commands';

test('Rust catalog retains the original Discord registrations, including arguments', async () => {
  const go = await Bun.file(new URL('../../internal/control/bot.go', import.meta.url)).text();
  const definitions = go.split('return []*discordgo.ApplicationCommand{')[1].split('\n\t}')[0];
  const registered = [
    ...definitions.matchAll(
      /\{Name: "(\w+)", Description: .*?(?=\{Name: "\w+", Description: |\n|$)/g,
    ),
  ].map(([definition, name]) =>
    [name, ...Array.from(definition.matchAll(/Type: \w+, Name: "(\w+)"/g), (m) => m[1])].join(' '),
  );
  const names = commands.map(([name, , , args]) =>
    [name, ...(args?.replace(/[[\]]/g, '').split(' ') ?? [])].join(' '),
  );
  expect(names).toEqual(expect.arrayContaining(registered));
  expect(new Set(commands.map(([name]) => name)).size).toBe(commands.length);
  expect(normalize('  Đổi Vị TRÍ ')).toBe('doi vi tri');
});
