// The page's side of the scheduler (src/host/web/thread.rs). Each guest thread is a WebAssembly
// stack that JSPI pauses; Rust picks who runs, and this resumes it with its own in-memory stack
// pointer. While every thread is paused the pointer is the main stack's, for the page's calls.
let ex; // the runtime's exports
let mainTop;
let current = null; // the task that runs
let scheduled = false;
let timer = 0;
let hidden = false;
let stopped = false;
let main = null; // { name, task, resolve, reject }: the first thread of `run`
const tasks = new Map();
// (a message is a turn of the event loop without the delay a timer of 0 has)
const channel = new MessageChannel();
channel.port1.onmessage = () => {
	scheduled = false;
	turn();
};

function kick() {
	if (!scheduled) {
		scheduled = true;
		channel.port2.postMessage(0);
	}
}

// ---- what the runtime imports ----

export const suspend = new WebAssembly.Suspending(() => {
	const task = current;
	task.sp = ex.__stack_pointer.value;
	ex.__stack_pointer.value = mainTop;
	current = null;
	kick();
	return new Promise((resume) => {
		task.resume = resume;
	}).then(() => {
		// the last thing before this stack runs again
		current = task;
		ex.__stack_pointer.value = task.sp;
	});
});

export function spawn(id, stackTop) {
	tasks.set(id >>> 0, { id: id >>> 0, sp: stackTop >>> 0, resume: null });
	kick();
}

export function wake() {
	kick();
}

// ---- the loop ----

function over(task) {
	current = null;
	ex.__stack_pointer.value = mainTop;
	tasks.delete(task.id);
	ex.sched_finish(task.id);
	if (main && task.id === main.task) {
		const { resolve } = main;
		main = null;
		resolve();
	}
	kick();
}

function failed(error) {
	// after the game ended (`exited`), the trap that follows is no failure
	if (stopped) {
		main?.resolve();
		return;
	}
	stopped = true;
	console.error(error);
	main?.reject(error);
}

function start(task) {
	current = task;
	ex.__stack_pointer.value = task.sp;
	const first = main && task.id === main.task;
	const call = WebAssembly.promising(first ? ex[main.name] : ex.task_main);
	const done = first ? call() : call(task.id);
	// (it ran until it paused, which put the pointer back, or to its end)
	if (current === task) {
		current = null;
		ex.__stack_pointer.value = mainTop;
	}
	done.then(() => over(task), failed);
}

function turn() {
	clearTimeout(timer);
	// (a lock given up in a plain call wakes the loop before anything drives it)
	if (!ex || stopped || hidden || current) return;
	ex.__stack_pointer.value = mainTop;
	const id = ex.sched_next();
	if (id < 0) {
		const delay = ex.sched_delay();
		if (delay >= 0) timer = setTimeout(turn, delay);
		return;
	}
	const task = tasks.get(id);
	if (task.resume) {
		const resume = task.resume;
		task.resume = null;
		current = task;
		resume();
	} else {
		start(task);
	}
}

export function drive(exports) {
	ex = exports;
	mainTop = ex.__stack_pointer.value;
	return {
		/** Run the export `name` as the first thread, until it returns. */
		run(name) {
			return new Promise((resolve, reject) => {
				main = { name, task: undefined, resolve, reject };
				main.task = ex.sched_main() >>> 0;
				kick();
			});
		},
		/** The page went out of sight (true) or is back: nothing runs meanwhile. */
		hidden(on) {
			hidden = on;
			ex.set_hidden(on ? 1 : 0);
			if (!on) kick();
		},
		/** The game has ended. */
		stop() {
			stopped = true;
		},
		/** For tests under Node, whose process an open port keeps alive. */
		close() {
			stopped = true;
			clearTimeout(timer);
			channel.port1.close();
		},
	};
}
