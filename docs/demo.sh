# What the screenshots show:
#   dysterm --snapshot docs/console.png -e bash docs/demo.sh
printf '\e]0;tower: ~/reactor\a'
p='\e[92moperator@tower\e[0m:\e[94m~/reactor\e[0m$ '
printf "${p}git status\n"
printf 'On branch \e[1mmain\e[0m\nChanges to be committed:\n\t\e[32mmodified:   src/containment.rs\n\tnew file:   src/runes.rs\e[0m\n'
printf 'Changes not staged for commit:\n\t\e[31mdeleted:    maintenance.log\e[0m\n\n'
printf "${p}./survey --all\n"
printf '┌──────────┬─────────┬───────────┐   ╔═══════════╦════════╗\n'
printf '│ POWER    │ \e[32mMAINS\e[0m   │ ▁▂▃▄▅▆▇█▇ │   ║ SECTOR 7  ║ \e[91mLOST\e[0m   ║\n'
printf '├──────────┼─────────┼───────────┤   ╠═══════════╬════════╣\n'
printf '│ COOLING  │ \e[33mPASSIVE\e[0m │ ▇▆▅▄▃▂▁▁▁ │   ║ ᛊᛖᚲᛏᛟᚱ 8  ║ \e[32mHOLDS\e[0m  ║\n'
printf '└──────────┴─────────┴───────────┘   ╚═══════════╩════════╝\n\n'
for c in 0 8; do for i in 0 1 2 3 4 5 6 7; do printf "\e[48;5;$((c+i))m       \e[0m"; done; echo; done
for c in $(seq 0 55); do printf "\e[48;2;$((c*4));$((196-c*2));$((80+c*2))m \e[0m"; done; printf '\n\n'
printf '\e[1mbold\e[0m \e[3mitalic\e[0m \e[4munder\e[0m \e[4:3m\e[58;2;255;111;94mcurly\e[0m \e[9mstruck\e[0m \e[2mdim\e[0m \e[7m inverse \e[0m čćžšđ 日本語 ⣿⣷⣶⣤⣀\n\n'
printf "$p"
sleep 60
