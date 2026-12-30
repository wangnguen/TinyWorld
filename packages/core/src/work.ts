// Tasks of an OpenProject server (Work page of the Notes window), matches crates/backend/src/work.rs.

/** The name of a priority or a status, with the color it has on the server (`#rrggbb`). */
export interface WorkLabel {
  name: string;
  color: string | null;
}

/** A status that a task can get. `get_work_statuses` tells all of them, none when the user may not change it. */
export interface WorkStatus extends WorkLabel {
  id: number;
  /** A task with it is not open any more. */
  closed: boolean;
}

export interface WorkComment {
  id: number;
  /** When it was written, in ISO format. */
  at: string;
  /** Markdown. */
  text: string;
  /** Written by the user and not by somebody else. */
  mine: boolean;
  /** Where it stands on the page with the activity of the task. Empty until the server told. */
  anchor: string;
}

/** An issue elsewhere that a task links to. */
export interface WorkIssue {
  url: string;
  number: number;
}

export interface WorkTask {
  id: number;
  title: string;
  project: string;
  status: WorkLabel;
  priority: WorkLabel;
  /** Markdown. */
  text: string;
  /** The oldest first. */
  comments: WorkComment[];
  issues: WorkIssue[];
  /** Goes up with most changes on the server. */
  version: number;
  /** Its page on the server. */
  url: string;
  /** What the user wrote about it, only on this computer. */
  note: string;
  /** The latest comment the user has seen; later ones are new. */
  seen: number;
  /** New comments of others. */
  unread: number;
  /** The task itself is new. */
  fresh: boolean;
  /** On the screen as a sheet of paper. */
  pinned: boolean;
}

export interface WorkOptions {
  /** The server is read and the Work page is there. */
  on: boolean;
  /** Minutes between two readings. */
  minutes: number;
  tellTasks: boolean;
  tellComments: boolean;
  tellStatus: boolean;
  /** Stands in front of the number of a task that is copied, such as `ABC-`. */
  prefix: string;
}

/** The Telegram bot that shows the tasks on the phone of the user, matches `View` in crates/backend/src/work/phone.rs. */
export interface WorkPhone {
  /** Its name, empty until there is one. */
  bot: string;
  /** To be sent to the bot from the phone. Null once it is paired, or when it is too old. */
  code: string | null;
  paired: boolean;
  /** Why the bot does not answer. */
  problem: string | null;
}

/** Answer of `get_work` and of every command that changes it. */
export interface WorkState {
  options: WorkOptions;
  /** Empty until the user connects. */
  address: string;
  /** Seconds since 1970. */
  readAt: number | null;
  /** Why the last reading failed. */
  problem: { code: string; message: string } | null;
  /** The token of an earlier tool can be used to connect. */
  spare: boolean;
  /** The most urgent first. */
  tasks: WorkTask[];
  /** Closed tasks with a note of the user. */
  done: WorkTask[];
  phone: WorkPhone;
}

/** Limits of `WorkOptions.minutes`, like `MINUTES` in work.rs. */
export const WORK_MINUTES = { min: 1, max: 240 } as const;
