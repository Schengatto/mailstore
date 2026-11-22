const noCommentsRule = {
  meta: {
    type: 'problem',
    schema: [],
    messages: {
      commentFound: 'Comments are not allowed: make the code self-explanatory.',
    },
  },
  create(context) {
    const { sourceCode } = context
    return {
      Program() {
        for (const comment of sourceCode.getAllComments()) {
          if (comment.type !== 'Shebang') {
            context.report({ loc: comment.loc, messageId: 'commentFound' })
          }
        }
      },
    }
  },
}

export default noCommentsRule
