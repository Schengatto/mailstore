pub fn function_at_line_limit() -> u32 {
    let mut total = 0;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total
}

pub fn long_function() -> u32 {
    let mut total = 0;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total += 1;
    total
}

pub fn function_at_complexity_limit(value: u32) -> u32 {
    let mut total = 0;
    if value == 1 {
        total += 1;
    }
    if value == 2 {
        total += 2;
    }
    if value == 3 {
        total += 3;
    }
    if value == 4 {
        total += 4;
    }
    if value == 5 {
        total += 5;
    }
    if value == 6 {
        total += 6;
    }
    if value == 7 {
        total += 7;
    }
    if value == 8 {
        total += 8;
    }
    if value == 9 {
        total += 9;
    }
    total
}

pub fn complex_function(value: u32) -> u32 {
    let mut total = 0;
    if value == 1 {
        total += 1;
    }
    if value == 2 {
        total += 2;
    }
    if value == 3 {
        total += 3;
    }
    if value == 4 {
        total += 4;
    }
    if value == 5 {
        total += 5;
    }
    if value == 6 {
        total += 6;
    }
    if value == 7 {
        total += 7;
    }
    if value == 8 {
        total += 8;
    }
    if value == 9 {
        total += 9;
    }
    if value == 10 {
        total += 10;
    }
    total
}

pub fn function_at_parameter_limit(first: u32, second: u32, third: u32, fourth: u32) -> u32 {
    first + second + third + fourth
}

pub fn wide_function(first: u32, second: u32, third: u32, fourth: u32, fifth: u32) -> u32 {
    first + second + third + fourth + fifth
}

pub struct Holder;

impl Holder {
    pub fn deep_method(&self) -> u32 {
        let mut total = 0;
        {
            {
                {
                    {
                        total += 1;
                    }
                }
            }
        }
        total
    }
}

pub fn unwrap_function(value: Option<u32>) -> u32 {
    value.unwrap()
}

pub fn expect_function(value: Option<u32>) -> u32 {
    value.expect("x")
}

pub fn free_function_at_limit() -> u32 {
    let mut total = 0;
    {
        {
            {
                {
                    total += 1;
                }
            }
        }
    }
    total
}

pub fn deep_free_function() -> u32 {
    let mut total = 0;
    {
        {
            {
                {
                    {
                        total += 1;
                    }
                }
            }
        }
    }
    total
}
