const SIGN_IN = /đăng nhập|\b(?:sign|signed|signing|log|logged|logging) in(?:to)?\b/i;
const ACCOUNT = /google|gemini|tài khoản|\baccount\b/i;
const PERK =
  /lịch sử|lưu|trò chuyện|đoạn chat|cá nhân h(?:oá|óa)|\b(?:history|saved?|chats?|conversations?)\b|personali[sz]/i;

/** "Sign in to your Google account to keep this chat": a pitch for the Gemini website, which the pet's chat is not. */
const isPitch = (sentence: string) => SIGN_IN.test(sentence) && ACCOUNT.test(sentence) && PERK.test(sentence);

/** One line of a reply without the pitch and without the small talk asked right after it. */
function cleanLine(line: string): string {
  const kept: string[] = [];
  let pitched = false;
  for (const sentence of line.split(/(?<=[.!?…])\s+/)) {
    if (isPitch(sentence)) pitched = true;
    else if (!pitched || !sentence.trimEnd().endsWith('?')) kept.push(sentence);
  }
  return pitched ? kept.join(' ') : line;
}

/**
 * Removes the invitation to sign in to Google that Gemini adds for signed-out visitors. The reply stays as it is when the
 * user asked about signing in or accounts, inside code blocks, and when nothing else would be left.
 */
export function withoutSignInPitch(reply: string, question: string): string {
  if (!SIGN_IN.test(reply) || SIGN_IN.test(question) || ACCOUNT.test(question)) return reply;
  let code = false;
  const lines = reply.split('\n').flatMap((line) => {
    if (line.trimStart().startsWith('```')) code = !code;
    const cleaned = code ? line : cleanLine(line);
    return cleaned === '' && line !== '' ? [] : [cleaned];
  });
  return lines.join('\n').trim() || reply;
}
