" Dystopia: phosphor on dark glass. Shipped with Dysterm.
"
" Green is the machine talking. Amber is a lamp: something to look at. Hazard
" yellow marks what matters. Red means STOP, so only errors and deletions have
" it.

set background=dark
highlight clear
if exists('syntax_on')
  syntax reset
endif
let g:colors_name = 'dystopia'

let s:c = {
      \ 'none':   ['NONE', 'NONE'],
      \ 'glass':  ['#07090a', 232], 'panel': ['#0f1315', 233],
      \ 'steel':  ['#1b1e21', 234], 'edge':  ['#343a3e', 237],
      \ 'faint':  ['#75807a', 243], 'dim':   ['#a9b3a6', 248],
      \ 'ink':    ['#e3e7df', 254], 'text':  ['#b9f5c9', 157],
      \ 'lo':     ['#145c2a', 22],  'phos':  ['#00c437', 35],
      \ 'hi':     ['#58ff80', 84],  'lamp':  ['#f0a640', 215],
      \ 'hazard': ['#c8a000', 178], 'cold':  ['#5fd6e6', 80],
      \ 'copper': ['#d98a5c', 173], 'alarm': ['#e0261b', 160],
      \ 'bad':    ['#ff6f5e', 203], 'rust':  ['#3a0d0a', 52],
      \ }

function! s:hl(group, fg, bg, ...) abort
  let l:attr = a:0 ? a:1 : 'NONE'
  execute 'highlight' a:group
        \ 'guifg=' . s:c[a:fg][0] 'ctermfg=' . s:c[a:fg][1]
        \ 'guibg=' . s:c[a:bg][0] 'ctermbg=' . s:c[a:bg][1]
        \ 'gui=' . l:attr 'cterm=' . l:attr
endfunction

" The glass
call s:hl('Normal', 'text', 'glass')
call s:hl('CursorLine', 'none', 'panel')
call s:hl('CursorColumn', 'none', 'panel')
call s:hl('ColorColumn', 'none', 'panel')
call s:hl('LineNr', 'edge', 'none')
call s:hl('CursorLineNr', 'hi', 'panel', 'bold')
call s:hl('SignColumn', 'faint', 'none')
call s:hl('FoldColumn', 'faint', 'none')
call s:hl('Folded', 'dim', 'steel')
call s:hl('NonText', 'edge', 'none')
call s:hl('SpecialKey', 'edge', 'none')
call s:hl('EndOfBuffer', 'edge', 'none')
call s:hl('Visual', 'none', 'lo')
call s:hl('Search', 'glass', 'hazard')
call s:hl('IncSearch', 'glass', 'lamp', 'bold')
call s:hl('MatchParen', 'glass', 'hi', 'bold')
call s:hl('Directory', 'phos', 'none')
call s:hl('Title', 'hi', 'none', 'bold')
call s:hl('Conceal', 'faint', 'none')

" The rack
call s:hl('StatusLine', 'hi', 'steel', 'bold')
call s:hl('StatusLineNC', 'faint', 'steel')
call s:hl('VertSplit', 'edge', 'none')
highlight! link WinSeparator VertSplit
call s:hl('TabLine', 'faint', 'steel')
call s:hl('TabLineFill', 'faint', 'steel')
call s:hl('TabLineSel', 'hi', 'glass', 'bold')
call s:hl('WildMenu', 'glass', 'phos', 'bold')
call s:hl('Pmenu', 'text', 'steel')
call s:hl('PmenuSel', 'glass', 'phos', 'bold')
call s:hl('PmenuSbar', 'none', 'steel')
call s:hl('PmenuThumb', 'none', 'edge')
highlight! link NormalFloat Pmenu

" What it says to you
call s:hl('ModeMsg', 'hi', 'none', 'bold')
call s:hl('MoreMsg', 'phos', 'none')
call s:hl('Question', 'lamp', 'none')
call s:hl('WarningMsg', 'lamp', 'none')
call s:hl('ErrorMsg', 'ink', 'alarm', 'bold')

" Code
call s:hl('Comment', 'faint', 'none', 'italic')
call s:hl('Constant', 'lamp', 'none')
call s:hl('String', 'hazard', 'none')
call s:hl('Identifier', 'text', 'none')
call s:hl('Function', 'hi', 'none')
call s:hl('Statement', 'phos', 'none', 'bold')
call s:hl('Operator', 'dim', 'none')
call s:hl('PreProc', 'copper', 'none')
call s:hl('Type', 'cold', 'none')
call s:hl('Special', 'lamp', 'none')
call s:hl('SpecialComment', 'dim', 'none', 'italic')
call s:hl('Delimiter', 'dim', 'none')
call s:hl('Underlined', 'cold', 'none', 'underline')
call s:hl('Ignore', 'edge', 'none')
call s:hl('Error', 'bad', 'rust')
call s:hl('Todo', 'glass', 'hazard', 'bold')

" Differences
call s:hl('DiffAdd', 'none', 'lo')
call s:hl('DiffChange', 'none', 'steel')
call s:hl('DiffDelete', 'bad', 'rust')
call s:hl('DiffText', 'glass', 'lamp', 'bold')
call s:hl('Added', 'phos', 'none')
call s:hl('Changed', 'lamp', 'none')
call s:hl('Removed', 'bad', 'none')

" Spelling and diagnostics
highlight SpellBad   guifg=NONE guibg=NONE gui=undercurl guisp=#ff6f5e ctermfg=203 ctermbg=NONE cterm=underline
highlight SpellCap   guifg=NONE guibg=NONE gui=undercurl guisp=#f0a640 ctermfg=215 ctermbg=NONE cterm=underline
highlight SpellRare  guifg=NONE guibg=NONE gui=undercurl guisp=#5fd6e6 ctermfg=80  ctermbg=NONE cterm=underline
highlight SpellLocal guifg=NONE guibg=NONE gui=undercurl guisp=#c8a000 ctermfg=178 ctermbg=NONE cterm=underline
call s:hl('DiagnosticError', 'bad', 'none')
call s:hl('DiagnosticWarn', 'lamp', 'none')
call s:hl('DiagnosticInfo', 'cold', 'none')
call s:hl('DiagnosticHint', 'faint', 'none')

delfunction s:hl
unlet s:c
