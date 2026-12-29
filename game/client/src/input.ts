export type Action = 'inspect' | 'back' | 'retry'
export type ActionInput = { source: 'keyboard' | 'mouse' | 'gamepad'; action: Action }
