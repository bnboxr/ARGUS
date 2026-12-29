// ARGUS seed compiler — lexer for the [[start]] … [[end]] graph language.
//
// Tokens: tags ([[start]] [[end]] and the generic [[name]] form used by
// [[region …]], [[effects …]] and fork arms), '>>', sigils (!exit !none !io),
// identifiers, unsigned literals, ':' ',' '(' ')' '->' and newlines.
// Whitespace (space/tab/CR) is not significant; newlines are. Comments are
// '//' to end of line.

import { CompileError } from "./diagnostics";

export type TokenKind =
  | "start"
  | "end"
  | "tagopen"
  | "tagclose"
  | "gtgt"
  | "sigil"
  | "ident"
  | "number"
  | "colon"
  | "comma"
  | "lparen"
  | "rparen"
  | "dot"
  | "arrow"
  | "string"
  | "newline"
  | "eof";

export interface Token {
  kind: TokenKind;
  text: string;
  line: number;
  col: number;
}

const MAX_U64 = 18446744073709551615n;
const SIGILS = new Set(["!exit", "!none", "!io", "!device", "!memory"]);

function isDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}

function isIdentStart(c: string): boolean {
  return (c >= "a" && c <= "z") || (c >= "A" && c <= "Z") || c === "_";
}

function isIdentPart(c: string): boolean {
  return isIdentStart(c) || isDigit(c);
}

export function lex(src: string, file: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  let line = 1;
  let col = 1;

  const fail = (message: string, atLine = line, atCol = col): never => {
    throw new CompileError(file, [{ line: atLine, col: atCol, message }]);
  };

  const push = (kind: TokenKind, text: string, atLine: number, atCol: number) => {
    tokens.push({ kind, text, line: atLine, col: atCol });
  };

  const advance = (n: number) => {
    i += n;
    col += n;
  };

  while (i < src.length) {
    const c = src[i]!;

    // Whitespace that carries no meaning.
    if (c === " " || c === "\t" || c === "\r") {
      advance(1);
      continue;
    }

    // Newline: significant (statements are line-oriented).
    if (c === "\n") {
      push("newline", "\n", line, col);
      i += 1;
      line += 1;
      col = 1;
      continue;
    }

    // Comment: '//' to end of line.
    if (c === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") {
        i += 1;
        col += 1;
      }
      continue;
    }

    // Tags: [[start]], [[end]], and the generic [[name]] form.
    if (c === "[") {
      const atLine = line;
      const atCol = col;
      if (src.startsWith("[[start]]", i)) {
        push("start", "[[start]]", atLine, atCol);
        advance(9);
        continue;
      }
      if (src.startsWith("[[end]]", i)) {
        push("end", "[[end]]", atLine, atCol);
        advance(7);
        continue;
      }
      if (src[i + 1] !== "[") {
        fail("unexpected character '[' — tags are written [[name]]");
      }
      let j = i + 2;
      while (j < src.length && isIdentPart(src[j]!)) j += 1;
      const word = src.slice(i + 2, j);
      if (word === "") {
        fail("empty tag '[[]]' — a tag needs a name");
      }
      push("tagopen", word, atLine, atCol);
      advance(j - i);
      continue;
    }

    if (c === "]") {
      if (src[i + 1] !== "]") {
        fail("unexpected character ']' — tags close with ']]'");
      }
      push("tagclose", "]]", line, col);
      advance(2);
      continue;
    }

    // '>>'
    if (c === ">") {
      if (src[i + 1] === ">") {
        push("gtgt", ">>", line, col);
        advance(2);
        continue;
      }
      fail("unexpected character '>' — the graph arrow is '>>'");
    }

    // '->' or a negative literal such as -1:i8.
    if (c === "-") {
      const atLine = line;
      const atCol = col;
      if (src[i + 1] === ">") {
        push("arrow", "->", line, col);
        advance(2);
        continue;
      }
      if (src[i + 1] !== undefined && isDigit(src[i + 1]!)) {
        let j = i + 1;
        while (j < src.length && isDigit(src[j]!)) j += 1;
        const text = src.slice(i, j);
        if (BigInt(text) < -(1n << 63n)) {
          fail(`integer literal ${text} does not fit in i64`, atLine, atCol);
        }
        push("number", text, atLine, atCol);
        advance(j - i);
        continue;
      }
      fail("unexpected character '-' — the region arrow is '->'", atLine, atCol);
    }

    if (c === ",") {
      push("comma", ",", line, col);
      advance(1);
      continue;
    }

    if (c === ":") {
      push("colon", ":", line, col);
      advance(1);
      continue;
    }

    if (c === "(") {
      push("lparen", "(", line, col);
      advance(1);
      continue;
    }

    if (c === ")") {
      push("rparen", ")", line, col);
      advance(1);
      continue;
    }

    // '.' separates a device from its register: uart.status
    if (c === ".") {
      push("dot", ".", line, col);
      advance(1);
      continue;
    }

    // A quoted path: the first text literal of the language, and only in
    // import lines (`[[takes "uart.argus"]]`). No escapes: a path ends at the
    // next '"' and may not span a line.
    if (c === '"') {
      const atLine = line;
      const atCol = col;
      let j = i + 1;
      while (j < src.length && src[j] !== '"' && src[j] !== "\n") j += 1;
      if (src[j] !== '"') {
        fail("unterminated path — a path closes with '\"' on the same line", atLine, atCol);
      }
      push("string", src.slice(i + 1, j), atLine, atCol);
      advance(j + 1 - i);
      continue;
    }

    // Sigils: '!exit', '!none', '!io', '!device', '!memory'.
    if (c === "!") {
      const atLine = line;
      const atCol = col;
      let j = i + 1;
      while (j < src.length && isIdentPart(src[j]!)) j += 1;
      const word = src.slice(i, j);
      if (!SIGILS.has(word)) {
        fail(`unknown sigil '${word}' — the seed knows !exit, !none, !io, !device and !memory`, atLine, atCol);
      }
      push("sigil", word, atLine, atCol);
      advance(word.length);
      continue;
    }

    // Unsigned literal.
    if (isDigit(c)) {
      const atLine = line;
      const atCol = col;
      let j = i;
      while (j < src.length && isDigit(src[j]!)) j += 1;
      const text = src.slice(i, j);
      if (BigInt(text) > MAX_U64) {
        fail(`integer literal ${text} does not fit in u64`, atLine, atCol);
      }
      push("number", text, atLine, atCol);
      advance(j - i);
      continue;
    }

    // Identifier; operations that check overflow carry a trailing '!'.
    if (isIdentStart(c)) {
      const atLine = line;
      const atCol = col;
      let j = i + 1;
      while (j < src.length && isIdentPart(src[j]!)) j += 1;
      if (src[j] === "!") j += 1;
      const text = src.slice(i, j);
      push("ident", text, atLine, atCol);
      advance(j - i);
      continue;
    }

    fail(`unexpected character '${c}'`);
  }

  push("eof", "", line, col);
  return tokens;
}
