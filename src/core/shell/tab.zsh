
# What envai offers for the words given: their names, and a line on each that
# is no wider than the terminal.
function _envai_ask {
  emulate -L zsh
  names=() shown=() kind=
  local name about line
  local -a abouts
  integer wide=0 at
  while IFS=$'\t' read -r name about; do
    case $name in
      :*) kind=$name ;;
      *)
        names+=("$name") abouts+=("$about")
        (( $#name > wide )) && wide=$#name
        ;;
    esac
  done < <(command envai complete -- "$@" 2>/dev/null)
  for (( at = 1; at <= $#names; at++ )); do
    line="${(r:wide:)names[at]}  $abouts[at]"
    (( COLUMNS > 20 && $#line >= COLUMNS )) && line="${line[1,COLUMNS-4]}..."
    shown+=("$line")
  done
}
# The order is envai's own: what is likeliest first.
function _envai {
  local -a names shown
  local kind
  _envai_ask "${(@Q)words[2,CURRENT-1]}" "${(Q)PREFIX}"
  case $kind in
    :dirs) _files -/ ;;
    :files) _files ;;
    *) compadd -l -V envai -d shown -a names ;;
  esac
}
function _envai_older {
  local -a names shown words
  local kind at
  read -cA words
  read -cn at
  _envai_ask "${(@Q)words[2,at]}"
  reply=("${names[@]}")
}
# The grey hint of zsh-autosuggestions, for a line that is one call of envai.
function _zsh_autosuggest_strategy_envai {
  emulate -L zsh
  typeset -g suggestion=
  [[ $1 == envai\ * ]] || return
  local -a typed names shown
  local kind
  typed=("${(@z)1}")
  [[ -n ${(M)typed:#(\;|\||\|\||&|&&|[<>]*)} ]] && return
  [[ $1 == *\  && $typed[-1] != *\  ]] && typed+=('')
  _envai_ask "${(@Q)typed[2,-1]}"
  (( $#names )) || return
  suggestion="${1[1,$#1-$#typed[-1]]}${(q-)names[1]}"
  [[ $suggestion == "$1"* ]] || suggestion=
}
if (( $+functions[compdef] )); then
  compdef _envai envai
else
  compctl -K _envai_older + -f envai
fi
if (( $+functions[_zsh_autosuggest_start] )) && [[ -z ${(M)ZSH_AUTOSUGGEST_STRATEGY:#envai} ]]; then
  ZSH_AUTOSUGGEST_STRATEGY+=(envai)
fi
